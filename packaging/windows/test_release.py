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


class Installer(unittest.TestCase):
    def test_metadata_matches_release_version(self):
        package.check_versions(package.REPO, package.VERSION)
        with self.assertRaisesRegex(ValueError, "versions disagree"):
            package.check_versions(package.REPO, "0.0.0")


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
