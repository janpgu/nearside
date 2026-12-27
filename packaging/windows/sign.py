"""Sign the verified NSIS build offline. The caller publishes the release separately."""

import base64
import hashlib
import json
import os
import shutil
import subprocess
import tempfile
import tomllib
from pathlib import Path
from urllib.parse import urljoin, urlsplit

ROOT = Path(__file__).resolve().parents[2]


def sign(build: Path, version: str):
    feed = os.environ["NEARSIDE_UPDATE_URL"]
    key = os.environ["NEARSIDE_UPDATE_PUBKEY"].strip()
    url = urlsplit(feed)
    if (url.scheme != "https" or not url.hostname or url.username is not None
            or url.query or url.fragment or not url.path.endswith("/latest.json")):
        raise ValueError("Use a credential-free HTTPS URL ending in /latest.json")
    installer = build / "Nearside-Setup-win-x64.exe"
    receipt = json.loads((build / "installer.json").read_text())
    if receipt != {
        "version": version,
        "sha256": hashlib.sha256(installer.read_bytes()).hexdigest(),
        "feed": feed,
        "key": key,
    }:
        raise ValueError("Rebuild with this version, public key and feed before signing")

    release = build / "release"
    release.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=release) as folder:
        stage = Path(folder)
        asset = stage / f"Nearside-{version}-Setup-win-x64.exe"
        shutil.copyfile(installer, asset)
        subprocess.run(
            [ROOT / "node_modules/.bin/tauri", "signer", "sign",
             "--app-version", version, asset], check=True, stdout=subprocess.DEVNULL,
        )
        signature = Path(str(asset) + ".sig").read_text().strip()
        public = stage / "public"
        proof = stage / "signature"
        public.write_bytes(base64.b64decode(key, validate=True))
        proof.write_bytes(base64.b64decode(signature, validate=True))
        subprocess.run(
            ["minisign", "-Vm", asset, "-p", public, "-x", proof], check=True,
        )
        if f"version:{version}" not in proof.read_text().splitlines()[2].split("\t"):
            raise ValueError("Missing version binding")
        manifest = {"version": version, "platforms": {"windows-x86_64": {
            "url": urljoin(feed, asset.name), "signature": signature,
        }}}
        (stage / "latest.json").write_text(json.dumps(manifest, indent=2) + "\n")
        asset.replace(release / asset.name)
        (stage / "latest.json").replace(release / "latest.json")


if __name__ == "__main__":
    package = tomllib.loads((ROOT / "src-tauri/Cargo.toml").read_text())["package"]
    sign(ROOT / "artifacts", package["version"])
