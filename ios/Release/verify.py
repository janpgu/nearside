"""Check the companion resources and, on macOS, the built device archive."""

import json
import plistlib
import re
import struct
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / "Nearside"


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def plist(path):
    with path.open("rb") as stream:
        return plistlib.load(stream)


def check_info(info):
    require(
        info.get("ITSAppUsesNonExemptEncryption") is False,
        "Review the companion export compliance declaration",
    )
    screen = info.get("UILaunchScreen", {})
    require(screen.get("UIColorName") == "LaunchBackground", "Missing launch color")
    require(screen.get("UIImageName") == "LaunchMark", "Missing launch image")
    require(
        len(info.get("UISupportedInterfaceOrientations~ipad", [])) == 4,
        "iPad must support all orientations",
    )


def check_sources():
    check_info(plist(ROOT / "Info.plist"))
    catalog = APP / "Assets.xcassets"
    for folder in (
        "AppIcon.appiconset",
        "LaunchMark.imageset",
        "LaunchBackground.colorset",
    ):
        path = catalog / folder
        assets = json.loads((path / "Contents.json").read_text())
        for image in assets.get("images", []):
            require((path / image["filename"]).is_file(), f"Missing asset in {folder}")
    icon = (catalog / "AppIcon.appiconset/AppIcon.png").read_bytes()
    require(
        icon[:8] == b"\x89PNG\r\n\x1a\n"
        and struct.unpack(">IIBB", icon[16:26]) == (1024, 1024, 8, 2),
        "Expected a 1024px RGB app icon without alpha",
    )
    privacy = plist(APP / "PrivacyInfo.xcprivacy")
    require(
        privacy
        == {
            "NSPrivacyTracking": False,
            "NSPrivacyTrackingDomains": [],
            "NSPrivacyCollectedDataTypes": [],
            "NSPrivacyAccessedAPITypes": [],
        },
        "Review changed privacy declarations",
    )


def check_archive(archive):
    bundle = archive / "Products/Applications/Nearside.app"
    info = plist(bundle / "Info.plist")
    check_info(info)
    require(info["CFBundleIdentifier"] == "app.nearside.companion", "Unexpected app ID")
    require(
        info["CFBundleSupportedPlatforms"] == ["iPhoneOS"],
        "Expected an iOS device build",
    )
    require(set(info["UIDeviceFamily"]) == {1, 2}, "Missing iPhone or iPad support")
    require(
        info["CFBundleIcons"]["CFBundlePrimaryIcon"]["CFBundleIconName"] == "AppIcon",
        "Missing primary app icon",
    )
    require((bundle / "Assets.car").is_file(), "Missing compiled assets")
    require(
        plist(bundle / "PrivacyInfo.xcprivacy") == plist(APP / "PrivacyInfo.xcprivacy"),
        "Archived privacy manifest differs from source",
    )
    permissions = {
        key for key, value in info.items() if key.endswith("UsageDescription") and value
    }
    require(
        permissions
        == {
            "NSCameraUsageDescription",
            "NSLocalNetworkUsageDescription",
            "NSPhotoLibraryAddUsageDescription",
        },
        "Review permission changes",
    )
    require(not info.get("UIBackgroundModes"), "Unexpected background modes")
    binary = bundle / info["CFBundleExecutable"]
    build = subprocess.check_output(
        ["xcrun", "vtool", "-show-build", binary], text=True
    )
    require(re.search(r"platform\s+IOS\b", build), "Wrong Mach-O platform")
    subprocess.run(["xcrun", "lipo", binary, "-verify_arch", "arm64"], check=True)
    print(
        "Device archive verified",
        info["CFBundleShortVersionString"],
        info["CFBundleVersion"],
        info["DTSDKName"],
    )


if __name__ == "__main__":
    check_sources()
    if len(sys.argv) > 1:
        check_archive(Path(sys.argv[1]))
    else:
        print("Companion resources verified")
