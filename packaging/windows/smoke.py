"""Install, upgrade and uninstall on a fresh runner and run the packaged MCP entry point."""

import contextlib
import ctypes
import hashlib
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

PLUGINS = Path("receiver/lib/gstreamer-1.0")
SCANNER = Path("receiver/libexec/gstreamer-1.0")
INSTALLED = [
    Path("Nearside.exe"),
    Path("WebView2Loader.dll"),
    Path("receiver/bin/uxplay.exe"),
    PLUGINS / "libgstlibav.dll",
    SCANNER / "gst-plugin-scanner.exe",
    Path("Uninstall.exe"),
]
# Binaries as an earlier version with other plugins and libraries would leave them.
OBSOLETE = [PLUGINS / "libgstretired.dll", Path("receiver/bin/avcodec-62.dll")]
USER_FILES = [Path("notes.txt"), PLUGINS / "notes.txt"]


def plant(root, files):
    for file in files:
        (root / file).parent.mkdir(parents=True, exist_ok=True)
        (root / file).write_text(f"planted {file.name}")


def check_intact(root, files):
    for file in files:
        path = root / file
        if not path.is_file() or path.read_text() != f"planted {file.name}":
            raise RuntimeError(f"Setup changed the user's file {path}")


def check_installed(root):
    for file in INSTALLED:
        if not (root / file).is_file():
            raise RuntimeError(f"Missing installed file {file}")


def check_upgraded(root):
    check_installed(root)
    for file in OBSOLETE:
        if (root / file).exists():
            raise RuntimeError(f"Upgrade left the obsolete file {file}")
    check_intact(root, USER_FILES)


def check_uninstalled(root):
    remaining = {p.relative_to(root) for p in root.rglob("*") if p.is_file()}
    if extra := remaining - set(USER_FILES):
        raise RuntimeError(f"Uninstall left {sorted(map(str, extra))}")
    check_intact(root, USER_FILES)


def check_version(root, version):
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


@contextlib.contextmanager
def locked(path):
    """Hold a file open without sharing, like a program that still uses it."""
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.CreateFileW.restype = ctypes.c_void_p
    generic_read, open_existing = 0x80000000, 3
    handle = kernel.CreateFileW(
        str(path), generic_read, 0, None, open_existing, 0, None
    )
    if handle == ctypes.c_void_p(-1).value:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        yield
    finally:
        kernel.CloseHandle(ctypes.c_void_p(handle))


def link_outside(root, outside):
    """Replace an installed folder with a junction to an unrelated one."""
    folder = root / SCANNER
    shutil.rmtree(folder)
    subprocess.run(["cmd", "/c", "mklink", "/J", folder, outside], check=True)


def main(setup, digest, version):
    if sys.platform != "win32" or os.getenv("NEARSIDE_RUNNER") != "github-hosted":
        raise RuntimeError("Run only on disposable GitHub-hosted Windows machines")
    local = Path(os.environ["LOCALAPPDATA"])
    root = local / "Programs/Nearside"
    if root.exists():
        raise RuntimeError("Refusing to overwrite an existing installation")
    if hashlib.sha256(setup.read_bytes()).hexdigest() != digest:
        raise ValueError("Installer does not match the packaging receipt")

    def install():
        return subprocess.run([setup, "/S"], timeout=90).returncode

    if code := install():
        raise RuntimeError(f"Setup failed with exit code {code}")
    check_installed(root)
    check_version(root, version)

    data, preferences = local / "Nearside", [Path("window.json")]
    outside, unrelated = local / "Unrelated", [Path("tool.dll")]
    plant(root, OBSOLETE + USER_FILES)
    plant(data, preferences)
    plant(outside, unrelated)
    link_outside(root, outside)

    # Neither a stale nor a current file that is in use may pass as a success.
    for file in (OBSOLETE[0], PLUGINS / "libgstlibav.dll"):
        with locked(root / file):
            if install() == 0:
                raise RuntimeError(f"Setup reported success with {file} in use")
        check_installed(root)

    if code := install():
        raise RuntimeError(f"Upgrade failed with exit code {code}")
    check_upgraded(root)
    check_version(root, version)

    subprocess.run([root / "Uninstall.exe", "/S"], check=True, timeout=90)
    # NSIS may delegate to a temporary uninstaller, so folders can vanish while listed.
    deadline = time.monotonic() + 30
    while True:
        try:
            check_uninstalled(root)
            break
        except (OSError, RuntimeError):
            if time.monotonic() > deadline:
                raise
            time.sleep(0.5)
    check_intact(data, preferences)
    check_intact(outside, unrelated)
    if [p.name for p in outside.iterdir()] != [unrelated[0].name]:
        raise RuntimeError("Setup wrote through a link outside the installation")


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(), *sys.argv[2:])
