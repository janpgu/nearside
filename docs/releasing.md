# Releasing

- [Download a Windows test build](#download-a-windows-test-build)
- [Build the Windows installer on Linux](#build-the-windows-installer-on-linux)
- [Signed updates](#signed-updates)
- [Internal TestFlight](#internal-testflight)

## Download a Windows test build

Open **Actions → Windows installer** and choose a successful run. The Windows verification summary links the unsigned x64 installer and matching receiver sources for seven days, or one day for pull requests. It also shows the installer checksum. Use the commit SHA to identify the build. These test builds never publish to the signed update feed.

The workflow runs on relevant changes to `main`, on pull requests that change packaging or the Rust toolchain, and on manual dispatches. It builds only after [Checks](development.md#ci-workflows) pass for the same commit. On a disposable Windows runner it then:

1. runs the cross-compiled GNU tests against the packaged app
2. verifies a fresh installation, including MCP startup and version
3. simulates an upgrade with outdated receiver files, user files, a linked folder and files in use
4. uninstalls and checks what remains

CI caches compiled UxPlay and FFmpeg by toolchain, input checksums, patch and build script. Local builds compile them from source by default.

## Build the Windows installer on Linux

The Debian build host needs:

- Node.js 24
- rustup, which installs the version pinned in `rust-toolchain.toml`
- Python 3.11+, MinGW-w64 GCC/G++ with UCRT support, CMake, Make, pkg-config, NASM, curl, GNU tar, patch, xz, zstd, NSIS 3.11 and 7-Zip

From the repository root:

```sh
rustup target add x86_64-pc-windows-gnu
npm ci
packaging/windows/build.sh
```

Run `rustup` inside the repository, so the target is added to the pinned toolchain.

The script verifies [pinned inputs](../packaging/windows/inputs.sha256), builds UxPlay and a shared FFmpeg with H.264, AAC and ALAC decoding, checks DLL imports, and compares the extracted installer with its staging directory. Set `NEARSIDE_CACHE` to reuse downloaded archives.

The default unsigned installer in `artifacts/` installs under `%LOCALAPPDATA%\Programs\Nearside` and creates a Start menu shortcut.

### Receiver files on upgrades

Setup removes `.dll` and `.exe` files that the new version does not contain from `receiver\bin`, `receiver\lib\gstreamer-1.0` and `receiver\libexec\gstreamer-1.0`. It does this last, does not recurse and leaves other files alone. If one of these folders is a link, Setup removes the link and not its target.

The build fails if a receiver binary is staged in another folder. Add the folder to `RECEIVER_CODE` in [package.py](../packaging/windows/package.py) in that case. Files dropped outside these folders are not cleaned up.

### Check before distribution

Test on a clean Windows 11 x64 machine without MSYS2:

- Check that no terminal opens.
- Try a wrong code, then retry with the displayed code.
- Verify audio, video and input.
- Close Nearside, confirm its receiver exits and test restarting and uninstalling.
- Upgrade from the previous version. Keep a receiver file in use and check that Setup offers Retry and Cancel and does not report success after Cancel.

For redistribution, provide the matching `Nearside-Receiver-Sources.zip` alongside the installer and review licensing and signing before release.

## Signed updates

Local builds make no update requests by default. The repository has no production certificate, signing key or hosting configuration. See [Updates](user-guide.md#updates) for what users see.

### 1. Configure the update feed

1. Generate a Tauri signing key outside the checkout with `node_modules/.bin/tauri signer generate -w /secure/path/nearside.key`. Keep the private key offline.
2. Before building, export these variables. Use a feed accessible without embedded credentials.

| Variable                 | Value                                       |
| ------------------------ | ------------------------------------------- |
| `NEARSIDE_UPDATE_PUBKEY` | Single-line contents of the key's .pub file |
| `NEARSIDE_UPDATE_URL`    | HTTPS URL ending in `/latest.json`          |

### 2. Configure Windows signing

Install osslsigncode and set these variables **before** building:

| Variable                       | Value                                                                                                                                                                                        |
| ------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `NEARSIDE_WINDOWS_SIGNER`      | Absolute path to your signing provider wrapper. It receives the unsigned input path and a new output path as its two arguments. Configure the provider for SHA-256 and trusted timestamping. |
| `NEARSIDE_WINDOWS_CERT_SHA256` | 64-digit SHA-256 fingerprint of the DER leaf certificate                                                                                                                                     |
| `NEARSIDE_WINDOWS_CA`          | Optional. Use only for an explicitly trusted CA bundle.                                                                                                                                      |

Then [build the installer](#build-the-windows-installer-on-linux). Packaging signs the app, uninstaller and installer, verifies the chain and fingerprint, and checks that signing preserved each payload. Keep provider credentials outside the checkout.

### 3. Stage the update

On the Linux signing host, install Minisign and osslsigncode. Set `TAURI_SIGNING_PRIVATE_KEY_PATH` and supply the password through `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Keep the same public feed, key and certificate fingerprint.

Run `python3 packaging/windows/sign.py` to stage a version-bound update, matching receiver sources and manifest in `artifacts/release`. This step verifies both artifacts against the build receipt and checks the update signature with Minisign.

### 4. Publish

Test a clean install and an upgrade from a prior signed version before publishing.

Run the signing command with `--publish /mounted/feed-directory`, pointing to an existing local directory served at the configured HTTPS path. This requires Windows signing and a filesystem that supports hard links, advisory locks and atomic rename. It installs versioned files first, refuses conflicting files and downgrades, and switches `latest.json` last. Serve the manifest with revalidation.

Run `python3 -m unittest discover -s packaging/windows` to check the publication safeguards.

## Internal TestFlight

### Run a release

1. After the changes land on `main` and the Apple checks pass, choose **Actions → Internal TestFlight → Run workflow** and select **main**.
2. For a combined release, leave the Windows option on. The installer and companion then use the same commit. Uncheck it for an iOS-only release.
3. Explicitly check the upload box.

[Checks](development.md#ci-workflows) must pass for the same commit before any upload, including for iOS-only releases. A combined release also requires Windows verification and matching release versions. Its summary includes recent changes and both Windows downloads.

The workflow uses its run number as the build number. Start a fresh run for a new build. The run summary reports the exact build's processing and internal testing status. If it is still processing or the status check fails, check App Store Connect before retrying.

Only the upload and status step gets Apple credentials. Pull request checks use unsigned builds and test doubles. The workflow requests an internal-only build. It does not publish to the App Store or invite testers.

### First-time setup

1. After Apple activates the developer membership, register the explicit App ID `app.nearside.companion` and create its iOS app record in [App Store Connect](https://appstoreconnect.apple.com/). If the identifier is unavailable, update the project and archive check together before proceeding.
2. Use a protected GitHub environment named `testflight`, restricted to reviewed `main` builds. Configure `APPLE_TEAM_ID` as an environment variable.
3. Store the [team API key](https://developer.apple.com/help/app-store-connect/get-started/app-store-connect-api/) in environment secrets: its ID in `ASC_KEY_ID`, the issuer UUID in `ASC_ISSUER_ID` and the original multiline .p8 contents in `ASC_PRIVATE_KEY`. The key must permit app upload and [cloud signing](https://developer.apple.com/help/account/certificates/cloud-managed-certificates/). Never commit the key or share it in chat.
4. After the first upload, add the build and your Apple account to an [internal test group](https://developer.apple.com/help/app-store-connect/test-a-beta-version/add-internal-testers/) and accept the invitation in TestFlight.

### Export declaration

The companion uses only system TLS, CryptoKit and Keychain. Its [export declaration](https://developer.apple.com/documentation/bundleresources/information-property-list/itsappusesnonexemptencryption) applies to new builds. Reassess it before adding any cryptography or third-party SDK. Resolve any outstanding questions for older uploads in App Store Connect.
