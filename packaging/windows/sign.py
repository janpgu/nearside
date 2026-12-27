"""Sign a verified NSIS build and optionally publish to a mounted HTTPS webroot."""

import argparse
import base64
import hashlib
import json
import os
import re
import shutil
import subprocess
import tempfile
import tomllib
from pathlib import Path
from urllib.parse import urljoin, urlsplit

import authenticode

ROOT = Path(__file__).resolve().parents[2]


def digest(path: Path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def stable(version):
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("Only stable releases can be published")
    return tuple(map(int, version.split(".")))


def publish(destination: Path, stage: Path, version: str, files: dict[Path, str]):
    """Publish immutable files first, then switch the feed on one filesystem."""
    import fcntl

    new = stable(version)
    current = destination / "latest.json"
    with tempfile.TemporaryDirectory(dir=destination) as folder:
        temp = Path(folder)
        for source, expected in files.items():
            copy = temp / source.name
            shutil.copyfile(source, copy)
            if digest(copy) != expected:
                raise ValueError("Release asset changed before publication")
            copy.chmod(0o644)
        manifest = temp / current.name
        shutil.copyfile(stage / current.name, manifest)
        manifest.chmod(0o644)
        lock = os.open(destination, os.O_DIRECTORY)
        try:
            fcntl.flock(lock, fcntl.LOCK_EX)
            if (
                current.exists()
                and stable(json.loads(current.read_text())["version"]) >= new
            ):
                raise ValueError(
                    "Refusing to overwrite or downgrade an existing release"
                )
            for source, expected in files.items():
                target = destination / source.name
                if target.exists():
                    if digest(target) != expected:
                        raise ValueError(
                            f"Existing release file differs: {source.name}"
                        )
                else:
                    os.link(temp / source.name, target)
            manifest.replace(current)
        finally:
            os.close(lock)


def sign(build: Path, version: str, destination: Path | None = None):
    feed = os.environ["NEARSIDE_UPDATE_URL"]
    key = os.environ["NEARSIDE_UPDATE_PUBKEY"].strip()
    url = urlsplit(feed)
    if (
        url.scheme != "https"
        or not url.hostname
        or url.username is not None
        or url.query
        or url.fragment
        or not url.path.endswith("/latest.json")
    ):
        raise ValueError("Use a credential-free HTTPS URL ending in /latest.json")
    installer = build / "Nearside-Setup-win-x64.exe"
    sources = build / "Nearside-Receiver-Sources.zip"
    receipt = json.loads((build / "installer.json").read_text())
    if receipt != {
        "version": version,
        "sha256": digest(installer),
        "sources_sha256": digest(sources),
        "authenticode": os.getenv("NEARSIDE_WINDOWS_CERT_SHA256", "").lower() or None,
        "feed": feed,
        "key": key,
    }:
        raise ValueError(
            "Rebuild with this version, public key and feed before signing"
        )

    if destination and not receipt["authenticode"]:
        raise ValueError("Publication requires a Windows-signed installer")

    release = build / "release"
    release.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=release) as folder:
        stage = Path(folder)
        asset = stage / f"Nearside-{version}-Setup-win-x64.exe"
        shutil.copyfile(installer, asset)
        if digest(asset) != receipt["sha256"]:
            raise ValueError("Installer changed during signing")
        if leaf := receipt["authenticode"]:
            authenticode.verify(asset, leaf)
        archive = stage / f"Nearside-{version}-Receiver-Sources.zip"
        shutil.copyfile(sources, archive)
        if digest(archive) != receipt["sources_sha256"]:
            raise ValueError("Sources changed during signing")
        subprocess.run(
            [
                ROOT / "node_modules/.bin/tauri",
                "signer",
                "sign",
                "--app-version",
                version,
                asset,
            ],
            check=True,
            stdout=subprocess.DEVNULL,
        )
        signature = Path(str(asset) + ".sig").read_text().strip()
        public = stage / "public"
        proof = stage / "signature"
        public.write_bytes(base64.b64decode(key, validate=True))
        proof.write_bytes(base64.b64decode(signature, validate=True))
        subprocess.run(
            ["minisign", "-Vm", asset, "-p", public, "-x", proof],
            check=True,
        )
        if f"version:{version}" not in proof.read_text().splitlines()[2].split("\t"):
            raise ValueError("Missing version binding")
        manifest = {
            "version": version,
            "platforms": {
                "windows-x86_64": {
                    "url": urljoin(feed, asset.name),
                    "signature": signature,
                }
            },
        }
        (stage / "latest.json").write_text(json.dumps(manifest, indent=2) + "\n")
        if destination:
            publish(
                destination,
                stage,
                version,
                {
                    asset: receipt["sha256"],
                    archive: receipt["sources_sha256"],
                },
            )
        archive.replace(release / archive.name)
        asset.replace(release / asset.name)
        (stage / "latest.json").replace(release / "latest.json")


if __name__ == "__main__":
    package = tomllib.loads((ROOT / "src-tauri/Cargo.toml").read_text())["package"]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--publish", type=Path, help="existing local directory served at the update URL"
    )
    sign(ROOT / "artifacts", package["version"], parser.parse_args().publish)
