"""Sign a staged executable using a separate, operator-provided signing tool."""

import os
import re
import struct
import subprocess
import sys
import tempfile
from pathlib import Path


def identity():
    signer = os.getenv("NEARSIDE_WINDOWS_SIGNER")
    leaf = os.getenv("NEARSIDE_WINDOWS_CERT_SHA256")
    if not signer and not leaf:
        return None
    if not (
        signer
        and Path(signer).is_absolute()
        and re.fullmatch(r"[a-fA-F0-9]{64}", leaf or "")
    ):
        raise ValueError(
            "Set an absolute Windows signer path and SHA-256 certificate fingerprint"
        )
    return leaf.lower()


def verify(path, leaf):
    command = ["osslsigncode", "verify", "-require-leaf-hash", "sha256:" + leaf]
    if ca := os.getenv("NEARSIDE_WINDOWS_CA"):
        command.extend(["-CAfile", ca])
    subprocess.run([*command, "-in", path], check=True, stdout=subprocess.DEVNULL)


def payload(data):
    # Authenticode updates the PE checksum, certificate directory and 8-byte
    # aligned trailing certificate table. Reject changes to everything else.
    data = bytearray(data)
    pe = struct.unpack_from("<I", data, 60)[0]
    header = pe + 24
    magic = struct.unpack_from("<H", data, header)[0]
    directory = header + {0x10B: 96, 0x20B: 112}[magic] + 4 * 8
    offset, size = struct.unpack_from("<II", data, directory)
    if size:
        if offset + size != len(data) or offset < directory + 8:
            raise ValueError("Unexpected PE certificate location")
        del data[offset:]
    data[header + 64 : header + 68] = bytes(4)
    data[directory : directory + 8] = bytes(8)
    data.extend(bytes(-len(data) % 8))
    return data


def sign_executable(path):
    leaf = identity()
    if not leaf:
        raise ValueError("Windows signing is not configured")
    before = payload(path.read_bytes())
    with tempfile.TemporaryDirectory(dir=path.parent) as temp:
        signed = Path(temp) / "signed.exe"
        subprocess.run(
            [os.environ["NEARSIDE_WINDOWS_SIGNER"], path, signed], check=True
        )
        verify(signed, leaf)
        if payload(signed.read_bytes()) != before:
            raise ValueError("Windows signer changed the executable payload")
        signed.replace(path)


if __name__ == "__main__":
    sign_executable(Path(sys.argv[1]))
