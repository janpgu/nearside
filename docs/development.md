# Development

## Windows app

Install [Node.js 24](https://nodejs.org/), [rustup](https://rustup.rs/) and the [Tauri prerequisites for Windows](https://v2.tauri.app/start/prerequisites/). rustup installs the Rust version from [rust-toolchain.toml](../rust-toolchain.toml).

```powershell
npm ci
npm run tauri dev
```

Mirroring also needs the patched receiver. Copy the `receiver` folder from an installed version of Nearside, or from the [installer build](releasing.md#build-the-windows-installer), next to the executable:

```powershell
New-Item -ItemType Directory -Force src-tauri/target/debug
Copy-Item -Recurse -Force "$env:LOCALAPPDATA/Programs/Nearside/receiver" src-tauri/target/debug/
```

### Cross-compile from Linux

Install MinGW-w64, then run:

```sh
rustup target add x86_64-pc-windows-gnu
npm run build
cd src-tauri
cargo build --locked --release --features custom-protocol --target x86_64-pc-windows-gnu
```

## Companion app

Open `ios/Nearside.xcodeproj` in Xcode 16 or newer, select your development team, choose a unique bundle ID and run it on your device. The layout for the open iPhone Duo needs the iOS 27.1 SDK.

To check an unsigned device build:

```sh
RUNNER_TEMP="$(mktemp -d)" ios/Release/archive.sh CODE_SIGNING_ALLOWED=NO
```

## Tests

These run on Windows, Linux and macOS:

```sh
npm run format:check
npm run lint
npm test
npm run build
cd src-tauri
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

`npm run test:windows` records a test pattern in WebView2 and closes the window while recording. It needs a Windows desktop session.

The release scripts have their own tests:

```sh
python3 -m unittest discover -s packaging/windows
python3 -m unittest discover -s .github/scripts
python3 ios/Tests/test_release.py
node --test ios/Tests/status.test.mjs
```

Rust and TypeScript share example messages in [tests/contract](../tests/contract). Update them when you change a request or the status. The filename rules of the desktop app and the companion are both tested against [names.json](../src-tauri/src/transfer/names.json).

AirPlay, Bluetooth and playback need [device testing](device-testing.md).

## Continuous integration

| Workflow                                                   | Trigger                                              | Purpose                                                           |
| ---------------------------------------------------------- | ---------------------------------------------------- | ----------------------------------------------------------------- |
| [Checks](../.github/workflows/checks.yml)                  | Pull requests, `main`                                | Formatting, lint and tests on Linux, and lint for the Windows app |
| [Windows integration](../.github/workflows/windows.yml)    | Pull requests that change the desktop app            | Tests with WebView2, pipes and Windows APIs                       |
| [Apple companion](../.github/workflows/ios.yml)            | Pull requests that change the companion or transfers | Swift and Rust interoperability, and an unsigned archive          |
| [iPhone simulator](../.github/workflows/simulator.yml)     | Pull requests that change the companion              | UI tests on iPhone Duo                                            |
| [Windows installer](../.github/workflows/installer.yml)    | `main`, and pull requests that change packaging      | Installer build, installation and upgrade test                    |
| [Internal TestFlight](../.github/workflows/testflight.yml) | Manual                                               | Companion [release](releasing.md#companion-app)                   |
| [CI performance](../.github/workflows/performance.yml)     | Manual                                               | Job durations and cache hits                                      |

The installer and TestFlight workflows require Checks to pass for the same commit. All workflows can also be started manually.

## Measure performance

Run this in PowerShell while a mirror is visible:

```powershell
./tests/windows/measure.ps1 -Samples 30 -Summary
```

It reports CPU, committed memory and GPU use of Nearside and its child processes. Compare results only for the same device, scale and activity. For frame times, use **Mirror tools → Performance**. For click latency, see [device testing](device-testing.md#latency).
