"""Stage the pinned Windows runtime and verify the resulting NSIS download."""

import hashlib
import json
import os
import re
import shutil
import subprocess
import tomllib
import zipfile
from pathlib import Path, PureWindowsPath

import authenticode

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
OUT = REPO / "artifacts"
CACHE = Path.cwd().parent
STAGE = Path.cwd() / "stage"
SDK = Path("ucrt64")
FFMPEG = Path("ffmpeg-9.1")
TARGET = "x86_64-pc-windows-gnu"
VERSION = tomllib.loads((REPO / "src-tauri/Cargo.toml").read_text())["package"][
    "version"
]
# Folders the receiver loads code from. Setup removes binaries of earlier versions here.
RECEIVER_CODE = [
    Path("receiver/bin"),
    Path("receiver/lib/gstreamer-1.0"),
    Path("receiver/libexec/gstreamer-1.0"),
]
PLUGINS = [
    "coreelements",
    "app",
    "playback",
    "autodetect",
    "videoparsersbad",
    "libav",
    "videocrop",
    "videoconvertscale",
    "videofilter",
    "d3d11",
    "audioconvert",
    "audioresample",
    "volume",
    "level",
    "wasapi",
    "wasapi2",
    "directsound",
    "typefindfunctions",
    "debug",
]
SYSTEM = {
    "advapi32",
    "avrt",
    "bcrypt",
    "bcryptprimitives",
    "combase",
    "comctl32",
    "comdlg32",
    "crypt32",
    "d2d1",
    "d3d11",
    "dnsapi",
    "dsound",
    "dwmapi",
    "dxgi",
    "gdi32",
    "imm32",
    "iphlpapi",
    "kernel32",
    "ktmw32",
    "mmdevapi",
    "msimg32",
    "msvcrt",
    "ncrypt",
    "ntdll",
    "ole32",
    "oleaut32",
    "propsys",
    "rpcrt4",
    "secur32",
    "shell32",
    "shlwapi",
    "user32",
    "userenv",
    "winmm",
    "ws2_32",
    "wsock32",
}


def output(*args, **kwargs):
    return subprocess.check_output(args, text=True, errors="replace", **kwargs)


def imports(path):
    headers = output("x86_64-w64-mingw32-objdump", "-p", path)
    if "pei-x86-64" not in headers:
        raise ValueError(f"Expected x64 binary: {path}")
    for dll in re.findall(r"dll name: (.*)", headers.lower()):
        if not dll.startswith("api-ms-win-") and dll.removesuffix(".dll") not in SYSTEM:
            yield dll


def stage_receiver():
    libs = {p.name.lower(): p for p in (SDK / "bin").glob("*.dll")}
    libs.update({p.name.lower(): p for p in FFMPEG.glob("lib*/*.dll")})
    pending = [
        Path("ux/uxplay.exe"),
        SDK / "libexec/gstreamer-1.0/gst-plugin-scanner.exe",
    ]
    pending.extend(SDK / f"lib/gstreamer-1.0/libgst{name}.dll" for name in PLUGINS)
    seen = set()
    while pending:
        path = pending.pop()
        if path in seen:
            continue
        seen.add(path)
        for dll in imports(path):
            if dll not in libs:
                raise ValueError(f"{path} requires missing DLL {dll}")
            pending.append(libs[dll])
        relative = (
            path.relative_to(SDK)
            if path.is_relative_to(SDK)
            else Path("bin") / path.name
        )
        dest = STAGE / "receiver" / relative
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(path, dest)


def check_versions(root, version):
    app = root / "src-tauri"
    lock = json.loads((root / "package-lock.json").read_text())
    versions = {
        json.loads((root / "package.json").read_text())["version"],
        lock["version"],
        lock["packages"][""]["version"],
        json.loads((app / "tauri.conf.json").read_text())["version"],
    }
    packages = tomllib.loads((app / "Cargo.lock").read_text())["package"]
    binary = [item["version"] for item in packages if item["name"] == "nearside"]
    if versions != {version} or binary != [version]:
        raise ValueError("Nearside package, lockfile and installer versions disagree")


def stage_app():
    app = REPO / "src-tauri"
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    registry = next((cargo / "registry/src").glob("index.crates.io-*"))
    deps = output(
        "cargo",
        "tree",
        "--locked",
        "--target",
        TARGET,
        "--features",
        "custom-protocol",
        "-e",
        "normal",
        "--prefix",
        "none",
        "--format",
        "{p} {l}",
        cwd=app,
    ).splitlines()[1:]
    deps = sorted({line.removesuffix(" (*)") for line in deps})
    licenses = {}

    def collect(label, folder):
        for file in sorted(folder.iterdir()):
            if file.is_file() and file.name.lower().startswith(
                ("license", "copyright", "notice", "licence")
            ):
                licenses.setdefault(
                    file.read_text(errors="replace").strip(), []
                ).append(label)

    for line in deps:
        name, version, *_ = line.split()
        folder = registry / f"{name}-{version[1:]}"
        collect(f"{name} {version}", folder)
        if name == "webview2-com-sys":
            shutil.copy(folder / "x64/WebView2Loader.dll", STAGE)
    packages = json.loads((REPO / "package.json").read_text())["dependencies"]
    for name in [*packages, "scheduler"]:
        folder = REPO / "node_modules" / name
        meta = json.loads((folder / "package.json").read_text())
        label = f"{name} v{meta['version']}"
        deps.append(f"{label} {meta['license']}")
        collect(label, folder)

    with (STAGE / "DEPENDENCIES.txt").open("w") as file:
        print(f"Nearside {VERSION}", *deps, sep="\n", file=file)
        print(
            "WebView2Loader.dll — Microsoft Edge WebView2 SDK\nhttps://aka.ms/webview2/license",
            file=file,
        )
        for license_text, names in licenses.items():
            print("\n" + "-" * 70, ", ".join(names), license_text, sep="\n", file=file)
        for name in ("rust-alloc-no-stdlib", "webview2-rs"):
            print(name, (CACHE / name).read_text(), file=file)
        print("Unmodified MPL-2.0 dependencies and sources", file=file)
        for line in deps:
            if "MPL-2.0" in line:
                name, version, *_ = line.split()
                print(f"https://crates.io/crates/{name}/{version[1:]}", file=file)
        print(Path("/usr/share/common-licenses/MPL-2.0").read_text(), file=file)

    shutil.copyfile(
        app / "target" / TARGET / "release/nearside.exe", STAGE / "Nearside.exe"
    )
    if authenticode.identity():
        authenticode.sign_executable(STAGE / "Nearside.exe")
    for path in (STAGE / "Nearside.exe", STAGE / "WebView2Loader.dll"):
        for dll in imports(path):
            if dll != "webview2loader.dll":
                raise ValueError(f"Missing app dependency {dll}")
    for name in ("LICENSE", "THIRD-PARTY-NOTICES.txt"):
        shutil.copy(REPO / name, STAGE)
    shutil.copyfile(
        os.getenv("NSIS_LICENSE", "/usr/share/doc/nsis/copyright"), STAGE / "NSIS.txt"
    )


def stage_notices():
    notices = STAGE / "receiver/licenses"
    shutil.copytree(SDK / "share/licenses", notices)
    for path in ("LICENSE", "lib/llhttp/LICENSE-MIT", "lib/playfair/LICENSE.md"):
        dest = notices / "UxPlay" / path
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(Path("UxPlay") / path, dest)
    shutil.copy(FFMPEG / "COPYING.LGPLv2.1", notices)
    with (notices / "COMPONENTS.txt").open("w") as file:
        print("UxPlay 1.74 — GPL-3.0 — https://github.com/FDH2/UxPlay", file=file)
        print(
            "Modified by Nearside on 2026-12-25 and 2026-12-26 for private PIN input, retry limits, receiver shutdown, inline video, sender identification and local audio gain.",
            file=file,
        )
        print("FFmpeg 9.1 — LGPL-2.1-or-later — https://ffmpeg.org", file=file)
        print(
            "Source and build scripts accompany this installer in Nearside-Receiver-Sources.zip.",
            file=file,
        )
        print(
            "MSYS2 UCRT64 packages (selected shared libraries and plugins only)",
            file=file,
        )
        for line in (HERE / "inputs.sha256").read_text().splitlines():
            _, path = line.split()
            if path.startswith("packages/"):
                info = output("tar", "-xOf", CACHE / path, ".PKGINFO")
                print(file=file)
                for entry in info.splitlines():
                    if entry.startswith(
                        ("pkgname =", "pkgver =", "url =", "license =")
                    ):
                        print(entry, file=file)


def source_archive():
    with zipfile.ZipFile(OUT / "Nearside-Receiver-Sources.zip", "w") as archive:
        for line in (HERE / "inputs.sha256").read_text().splitlines():
            _, path = line.split()
            if not path.startswith("packages/"):
                archive.write(CACHE / path, path)
        for name in (
            "inputs.sha256",
            "build.sh",
            "package.py",
            "authenticode.py",
            "Nearside.nsi",
            "StopMcp.ps1",
            "uxplay.patch",
        ):
            archive.write(HERE / name, f"packaging/windows/{name}")
        for name in ("README.md", "docs/releasing.md"):
            archive.write(REPO / name, name)


def upgrade_script(files):
    current = {directory: [] for directory in RECEIVER_CODE}
    for path in files:
        if path.parts[0] == "receiver" and path.suffix.lower() in (".dll", ".exe"):
            if path.parent not in current:
                raise ValueError(f"Add {path.parent} to RECEIVER_CODE for upgrades")
            current[path.parent].append(path.name)
    parents = {d for path in RECEIVER_CODE for d in (path, *path.parents)} - {Path(".")}
    # RMDir removes a junction but not its target, and keeps a folder with files.
    # Setup must neither write nor delete through a link that leaves the install.
    yield "!macro UnlinkReceiver"
    for path in sorted(parents):
        yield f'RMDir "$INSTDIR\\{PureWindowsPath(path)}"'
    yield "!macroend"
    yield "!macro RemoveObsolete"
    for path, names in current.items():
        yield f'!insertmacro ObsoleteBegin "{PureWindowsPath(path)}"'
        yield from (f'${{AndIf}} $1 != "{name}"' for name in names)
        yield f'!insertmacro ObsoleteEnd "{PureWindowsPath(path)}"'
    yield "!macroend"


def installer():
    files = sorted(p.relative_to(STAGE) for p in STAGE.rglob("*") if p.is_file())
    directories = {d for path in files for d in path.parents if d != Path(".")}
    manifest = STAGE.parent / "uninstall.nsh"
    with manifest.open("w") as file:
        for path in files:
            print(f'Delete "$INSTDIR\\{PureWindowsPath(path)}"', file=file)
        for path in sorted(directories, reverse=True):
            print(f'RMDir "$INSTDIR\\{PureWindowsPath(path)}"', file=file)

    upgrade = STAGE.parent / "upgrade.nsh"
    upgrade.write_text("\n".join(upgrade_script(files)) + "\n")

    setup = STAGE.parent / "Nearside-Setup-win-x64.exe"
    subprocess.run(
        [
            "makensis",
            "-V2",
            *(["-DSIGN_WINDOWS"] if authenticode.identity() else []),
            f"-DSTAGE={STAGE}",
            f"-DOUTPUT={setup}",
            f"-DMANIFEST={manifest}",
            f"-DUPGRADE={upgrade}",
            f"-DVERSION={VERSION}",
            HERE / "Nearside.nsi",
        ],
        check=True,
    )
    if authenticode.identity():
        authenticode.sign_executable(setup)
    unpack = STAGE.parent / "extracted"
    subprocess.run([os.getenv("SEVENZIP", "7z"), "x", setup, f"-o{unpack}"], check=True)
    contents = {p.relative_to(unpack) for p in unpack.rglob("*") if p.is_file()}
    if contents != set(files) | {Path("Uninstall.exe")}:
        raise ValueError(f"Unexpected installer contents: {contents ^ set(files)}")
    for path in files:
        if (unpack / path).read_bytes() != (STAGE / path).read_bytes():
            raise ValueError(f"Incorrect installer payload: {path}")
    if leaf := authenticode.identity():
        authenticode.verify(unpack / "Uninstall.exe", leaf)
    shutil.copy(setup, OUT)
    with (OUT / "Nearside-Receiver-Sources.zip").open("rb") as file:
        sources_hash = hashlib.file_digest(file, "sha256").hexdigest()
    (OUT / "installer.json").write_text(
        json.dumps(
            {
                "version": VERSION,
                "sha256": hashlib.sha256(setup.read_bytes()).hexdigest(),
                "sources_sha256": sources_hash,
                "authenticode": authenticode.identity(),
                "feed": os.getenv("NEARSIDE_UPDATE_URL"),
                "key": os.getenv("NEARSIDE_UPDATE_PUBKEY"),
            }
        )
    )
    print(f"Verified {len(files)} files in {setup.name}")


if __name__ == "__main__":
    check_versions(REPO, VERSION)
    STAGE.mkdir()
    stage_app()
    stage_receiver()
    stage_notices()
    source_archive()
    installer()
