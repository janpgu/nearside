"""Install twice, run the packaged MCP entry point and uninstall on a fresh runner."""

import hashlib
import json
import os
import subprocess
import sys
import time
from pathlib import Path


def main(setup, digest, version):
    if sys.platform != "win32" or os.getenv("NEARSIDE_RUNNER") != "github-hosted":
        raise RuntimeError("Run only on disposable GitHub-hosted Windows machines")
    root = Path(os.environ["LOCALAPPDATA"]) / "Programs/Nearside"
    if root.exists():
        raise RuntimeError("Refusing to overwrite an existing installation")
    if hashlib.sha256(setup.read_bytes()).hexdigest() != digest:
        raise ValueError("Installer does not match the packaging receipt")

    for _ in range(2):
        subprocess.run([setup, "/S"], check=True, timeout=90)
        for file in (
            "Nearside.exe",
            "WebView2Loader.dll",
            "receiver/bin/uxplay.exe",
            "Uninstall.exe",
        ):
            if not (root / file).is_file():
                raise RuntimeError(f"Missing installed file {file}")
        request = {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"protocolVersion": "2025-06-18"},
        }
        result = subprocess.run(
            [root / "Nearside.exe", "--mcp"],
            input=json.dumps(request) + "\n",
            text=True,
            capture_output=True,
            check=True,
            timeout=20,
        )
        if json.loads(result.stdout)["result"]["serverInfo"]["version"] != version:
            raise RuntimeError("Installed app version differs from the receipt")

    subprocess.run([root / "Uninstall.exe", "/S"], check=True, timeout=90)
    # NSIS may delegate to a temporary uninstaller.
    for _ in range(60):
        if not root.exists():
            return
        time.sleep(0.5)
    raise RuntimeError("Uninstall left files in the installation directory")


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(), *sys.argv[2:])
