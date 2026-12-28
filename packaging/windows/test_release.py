"""Portable release checks for the Linux packaging host."""

import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import authenticode
import package
import sign
import smoke


class Installer(unittest.TestCase):
    def test_metadata_matches_release_version(self):
        package.check_versions(package.REPO, package.VERSION)
        with self.assertRaisesRegex(ValueError, "versions disagree"):
            package.check_versions(package.REPO, "0.0.0")


    def test_upgrade_keeps_exactly_the_staged_receiver_binaries(self):
        files = [
            Path("Nearside.exe"),
            Path("receiver/bin/uxplay.exe"),
            Path("receiver/bin/avcodec-63.dll"),
            Path("receiver/lib/gstreamer-1.0/libgstapp.dll"),
            Path("receiver/licenses/zlib/LICENSE"),
        ]
        script = list(package.upgrade_script(files))
        begin = script.index('!insertmacro ObsoleteBegin "receiver\\bin"')
        self.assertEqual(
            script[begin + 1 : begin + 4],
            [
                '${AndIf} $1 != "uxplay.exe"',
                '${AndIf} $1 != "avcodec-63.dll"',
                '!insertmacro ObsoleteEnd "receiver\\bin"',
            ],
        )
        self.assertEqual(sum("$1 !=" in line for line in script), 3)
        # A folder that lost its last binary is still cleaned.
        self.assertIn(
            '!insertmacro ObsoleteBegin "receiver\\libexec\\gstreamer-1.0"', script
        )

    def test_upgrade_unlinks_parents_first_and_never_recursively(self):
        script = list(package.upgrade_script([]))
        links = script[1 : script.index("!macroend")]
        self.assertEqual(links[0], 'RMDir "$INSTDIR\\receiver"')
        self.assertLess(
            links.index('RMDir "$INSTDIR\\receiver\\lib"'),
            links.index('RMDir "$INSTDIR\\receiver\\lib\\gstreamer-1.0"'),
        )
        self.assertFalse([line for line in links if "/r" in line])

    def test_new_code_folder_requires_upgrade_cleanup(self):
        with self.assertRaisesRegex(ValueError, "RECEIVER_CODE"):
            list(package.upgrade_script([Path("receiver/plugins/new.dll")]))


class Smoke(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        smoke.plant(self.root, smoke.INSTALLED + smoke.USER_FILES)

    def test_detects_obsolete_files_after_an_upgrade(self):
        smoke.check_upgraded(self.root)
        smoke.plant(self.root, smoke.OBSOLETE[:1])
        with self.assertRaisesRegex(RuntimeError, "obsolete"):
            smoke.check_upgraded(self.root)

    def test_uninstall_must_leave_only_the_users_files(self):
        with self.assertRaisesRegex(RuntimeError, "Uninstall left"):
            smoke.check_uninstalled(self.root)
        for file in smoke.INSTALLED:
            (self.root / file).unlink()
        smoke.check_uninstalled(self.root)
        (self.root / smoke.USER_FILES[0]).unlink()
        with self.assertRaisesRegex(RuntimeError, "user's file"):
            smoke.check_uninstalled(self.root)


class Publication(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.stage = Path(directory.name)
        self.site = self.stage / "site"
        self.site.mkdir()
        self.asset = self.stage / "Nearside-1.0.0-Setup-win-x64.exe"
        self.asset.write_bytes(b"installer")
        self.sources = self.stage / "Nearside-1.0.0-Receiver-Sources.zip"
        self.sources.write_bytes(b"sources")
        self.files = {path: sign.digest(path) for path in (self.asset, self.sources)}
        self.current = self.site / "latest.json"
        (self.stage / "latest.json").write_text(json.dumps({"version": "1.0.0"}))

    def publish(self):
        sign.publish(self.site, self.stage, "1.0.0", self.files)

    def test_publishes_files_and_keeps_version_immutable(self):
        self.publish()
        for asset in self.files:
            self.assertEqual(asset.read_bytes(), (self.site / asset.name).read_bytes())
        self.assertEqual(json.loads(self.current.read_text())["version"], "1.0.0")
        with self.assertRaises(ValueError):
            self.publish()

    def test_rejects_downgrade(self):
        self.current.write_text('{"version":"1.10.0"}')
        with self.assertRaises(ValueError):
            self.publish()
        self.assertFalse((self.site / self.asset.name).exists())

    def test_changed_sources_leave_old_feed_intact(self):
        self.current.write_text('{"version":"0.9.0"}')
        self.sources.write_bytes(b"changed")
        with self.assertRaises(ValueError):
            self.publish()
        self.assertEqual(json.loads(self.current.read_text())["version"], "0.9.0")

    def test_retry_after_interrupted_copy_does_not_replace_a_conflict(self):
        target = self.site / self.sources.name
        target.write_bytes(b"other")
        with self.assertRaises(ValueError):
            self.publish()
        self.assertFalse(self.current.exists())
        self.assertEqual(target.read_bytes(), b"other")
        target.unlink()
        self.publish()
        self.assertTrue(self.current.exists())

    def test_partial_signer_configuration_fails_closed(self):
        with (
            patch.dict(os.environ, {"NEARSIDE_WINDOWS_SIGNER": "/sign"}, clear=True),
            self.assertRaises(ValueError),
        ):
            authenticode.identity()

    def test_untrusted_feed_is_rejected_before_signing(self):
        for feed in (
            "http://example.org/latest.json",
            "https://user@example.org/latest.json",
            "https://example.org/latest.json?key=example",
        ):
            with (
                patch.dict(
                    os.environ,
                    NEARSIDE_UPDATE_URL=feed,
                    NEARSIDE_UPDATE_PUBKEY="fixture",
                ),
                self.assertRaisesRegex(ValueError, "credential-free"),
            ):
                sign.sign(self.stage, "1.0.0")
