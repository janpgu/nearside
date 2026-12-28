# Releasing

- [Test builds](#test-builds)
- [Build the Windows installer](#build-the-windows-installer)
- [Signed updates](#signed-updates)
- [Companion app](#companion-app)

## Test builds

Every relevant change on `main` produces an unsigned installer. Open **Actions → Windows installer**, choose a successful run and download the installer from its summary. You need to be signed in to GitHub. Downloads are available for seven days.

## Build the Windows installer

The installer is built on Debian 13. You need Node.js 24, rustup, Python 3.11 or newer, MinGW-w64 (GCC and G++ with UCRT), CMake, Make, pkg-config, NASM, curl, patch, xz, zstd, NSIS 3.11 and 7-Zip.

```sh
rustup target add x86_64-pc-windows-gnu
npm ci
packaging/windows/build.sh
```

The script downloads and verifies the [pinned sources](../packaging/windows/inputs.sha256), builds UxPlay and FFmpeg, and writes the installer and the matching receiver sources to `artifacts/`. Set `NEARSIDE_CACHE` to keep the downloads.

UxPlay is licensed under GPLv3. Always publish `Nearside-Receiver-Sources.zip` together with the installer.

### Receiver files

Setup removes `.dll` and `.exe` files that are no longer part of the receiver from `receiver\bin`, `receiver\lib\gstreamer-1.0` and `receiver\libexec\gstreamer-1.0`. If the receiver gains binaries in another folder, add it to `RECEIVER_CODE` in [package.py](../packaging/windows/package.py). The build fails until you do.

### Before publishing

Test on a clean Windows 11 PC:

- Install, connect with a wrong code and then the right one, and check picture, sound and input.
- Close Nearside and check that the receiver exits.
- Upgrade from the previous version, also while a receiver file is in use. Setup offers **Retry** and never reports success if a file could not be replaced.
- Uninstall.

Then go through [device testing](device-testing.md).

## Signed updates

Builds without an update feed never check for updates. To publish updates:

### 1. Configure the feed

Create a signing key outside the repository and keep it offline:

```sh
node_modules/.bin/tauri signer generate -w /secure/path/nearside.key
```

Set these variables before building:

| Variable                 | Value                                     |
| ------------------------ | ----------------------------------------- |
| `NEARSIDE_UPDATE_PUBKEY` | Contents of the `.pub` file               |
| `NEARSIDE_UPDATE_URL`    | Public HTTPS URL ending in `/latest.json` |

### 2. Configure code signing

Install osslsigncode and set these variables before building:

| Variable                       | Value                                                                                                                                   |
| ------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------- |
| `NEARSIDE_WINDOWS_SIGNER`      | Absolute path to a program that signs a file. It receives the input and output paths as arguments. Use SHA-256 and a trusted timestamp. |
| `NEARSIDE_WINDOWS_CERT_SHA256` | SHA-256 fingerprint of the signing certificate                                                                                          |
| `NEARSIDE_WINDOWS_CA`          | CA bundle, only if the certificate does not chain to a public authority                                                                 |

The build signs the app, the uninstaller and the installer, and verifies each signature.

### 3. Sign and publish

Install Minisign. Set `TAURI_SIGNING_PRIVATE_KEY_PATH` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, then run:

```sh
python3 packaging/windows/sign.py
python3 packaging/windows/sign.py --publish /mounted/feed-directory
```

The first command stages the update in `artifacts/release`. Test it before you run the second, which copies it to the folder served at the feed URL. Publishing requires code signing, refuses downgrades and conflicting files, and updates `latest.json` last. The folder must support hard links, file locks and atomic renames.

## Companion app

Open **Actions → Internal TestFlight → Run workflow** on `main` and select **upload**. By default, the workflow also builds a Windows installer of the same version. The run number becomes the build number, so start a new run for each build. If the run cannot confirm the upload, check App Store Connect before you try again.

### First-time setup

1. Register the App ID `app.nearside.companion` and create the app in [App Store Connect](https://appstoreconnect.apple.com/).
2. Create a protected GitHub environment named `testflight` that only `main` can use.
3. Add the environment variable `APPLE_TEAM_ID`, and the secrets `ASC_KEY_ID`, `ASC_ISSUER_ID` and `ASC_PRIVATE_KEY` from a [team API key](https://developer.apple.com/help/app-store-connect/get-started/app-store-connect-api/). The key needs permission to upload apps and to use [cloud signing](https://developer.apple.com/help/account/certificates/cloud-managed-certificates/).
4. After the first upload, add the build to an [internal test group](https://developer.apple.com/help/app-store-connect/test-a-beta-version/add-internal-testers/).

The app declares that it uses only the encryption built into iOS. Update the [export declaration](https://developer.apple.com/documentation/bundleresources/information-property-list/itsappusesnonexemptencryption) and the [privacy manifest](../ios/Nearside/PrivacyInfo.xcprivacy) if that or the data it uses changes.
