"""Exercise the upload guard and cleanup without Apple credentials or network access."""

import plistlib
import subprocess
import tempfile
import unittest
from pathlib import Path

RELEASE = Path(__file__).resolve().parents[1] / "Release"


class UploadTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        (self.root / "Nearside.xcarchive").mkdir()
        self.env = {
            "PATH": f"{self.root}:/usr/bin:/bin",
            "RUNNER_TEMP": str(self.root),
            "GITHUB_EVENT_NAME": "workflow_dispatch",
            "GITHUB_REF": "refs/heads/main",
            "APPLE_TEAM_ID": "team",
            "ASC_KEY_ID": "key",
            "ASC_ISSUER_ID": "issuer",
            "ASC_PRIVATE_KEY": "fixture",
        }
        self.stub("plutil", 'test "$1 $2 $3 $4" = "-insert teamID -string team"')
        self.stub(
            "xcodebuild",
            """
test "$1" = -exportArchive
test -z "${ASC_PRIVATE_KEY+x}"
while [[ $# -gt 0 ]]; do
  if [[ "$1" == -authenticationKeyPath ]]; then
    test "$(cat "$2")" = fixture
    test ! -x "$2"
    touch "$RUNNER_TEMP/export-called"
    exit "${RESULT:-0}"
  fi
  shift
done
exit 1
""",
        )

    def stub(self, name, script):
        executable = self.root / name
        executable.write_text("#!/bin/bash\nset -eu\n" + script)
        executable.chmod(0o700)

    def upload(self, **overrides):
        result = subprocess.run(
            [RELEASE / "upload.sh"],
            env=self.env | overrides,
            check=False,
            capture_output=True,
            text=True,
        )
        self.assertNotIn("fixture", result.stdout + result.stderr)
        self.assertEqual(list(self.root.glob("testflight.*")), [])
        return result.returncode

    def test_requires_manual_main_and_credentials(self):
        self.assertNotEqual(self.upload(GITHUB_EVENT_NAME="pull_request"), 0)
        self.assertNotEqual(self.upload(GITHUB_REF="refs/heads/feature"), 0)
        self.assertNotEqual(self.upload(ASC_PRIVATE_KEY=""), 0)
        self.assertFalse((self.root / "export-called").exists())

    def test_success_and_failure_clean_up(self):
        self.assertEqual(self.upload(), 0)
        self.assertTrue((self.root / "export-called").exists())
        self.assertEqual(self.upload(RESULT="42"), 42)

    def test_internal_only(self):
        options = plistlib.loads((RELEASE / "ExportOptions.plist").read_bytes())
        self.assertIs(options["testFlightInternalTestingOnly"], True)
        self.assertIs(options["manageAppVersionAndBuildNumber"], False)
        self.assertEqual(options["destination"], "upload")
        self.assertEqual(options["method"], "app-store-connect")


if __name__ == "__main__":
    unittest.main()
