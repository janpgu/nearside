# Development

## Set up Windows

Install Node.js 24, [rustup](https://rustup.rs/) with the MSVC host toolchain and the [Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/). [rust-toolchain.toml](../rust-toolchain.toml) pins the Rust version, and rustup installs it with Clippy and rustfmt. If your rustup does not install it automatically, run `rustup toolchain install` in the repository.

Development and installed builds use the same patched UxPlay receiver. For live mirroring, copy the complete `receiver` directory once from a matching Nearside installation, or use the staged receiver from the [installer build](releasing.md#build-the-windows-installer-on-linux). Repeat after receiver changes. Tests and frontend development work without it.

```powershell
npm ci
New-Item -ItemType Directory -Force src-tauri/target/debug
Copy-Item -Recurse -Force "$env:LOCALAPPDATA/Programs/Nearside/receiver" src-tauri/target/debug/
npm run tauri dev
```

For a standalone build, run `npm run tauri build -- --no-bundle` and place the same `receiver` directory beside the executable in `src-tauri/target/release`. Only development uses the Vite server.

## Checks

The Rust logic tests and frontend checks also run on Linux.

```sh
npm run format:check
npm run lint
npm test
npm run build
cd src-tauri
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

Release and packaging scripts have their own tests. Run them from the repository root:

```sh
node --test ios/Tests/status.test.mjs
python3 -m unittest discover -s packaging/windows
python3 -m unittest discover -s .github/scripts
python3 ios/Tests/test_release.py
```

### Message examples

The JSON files in [tests/contract](../tests/contract) hold example requests and statuses that the Rust and TypeScript tests share. If you change a message type in [control.rs](../src-tauri/src/control.rs), the status in [controller.rs](../src-tauri/src/controller.rs) or [bridge.ts](../src/bridge.ts), update the examples and both sides. `npm test` covers TypeScript and `cargo test` covers Rust requests on every platform. The Rust status test runs only on Windows. Transfer messages and other Tauri commands are not covered.

### Cross-compile for Windows

For a Windows GNU cross-build on Linux, install MinGW-w64 and add the target to the pinned toolchain. Run `rustup` inside the repository, so it does not add the target to your default toolchain instead.

```sh
rustup target add x86_64-pc-windows-gnu
npm run build
cd src-tauri
cargo build --locked --release --features custom-protocol --target x86_64-pc-windows-gnu
```

Include the matching x64 WebView2 loader if the executable imports it.

### Windows integration tests

Run `npm run test:windows` on a Windows desktop with WebView2 after `npm ci`. The [test harness](../src-tauri/src/windows_tests.rs) opens Nearside with a temporary profile, records a synthetic canvas, waits for the encoder's start event and requests a native close while frames are still arriving. It checks the resulting WebM for a header and video cluster, then removes the temporary files. The test binary alone accepts the synthetic source.

Physical Bluetooth, AirPlay and playback quality still require the [hardware tests](hardware-tests.md).

## Build the companion

The [companion](../ios) needs iOS or iPadOS 17 or later and a QR-capable device.

1. Open `ios/Nearside.xcodeproj` in Xcode 16 or newer on a Mac. Use the [iOS 27.1 SDK or newer](https://developer.apple.com/videos/play/tech-talks/111461/) for the full Duo display.
2. Select your development team and choose a unique bundle ID.
3. Run on your device. Installing a development build requires Apple signing and Developer Mode.

To check packaging without Apple credentials:

- Run `python3 ios/Release/verify.py` to check the icon, launch assets and privacy manifest.
- On a Mac with Xcode, run `RUNNER_TEMP="$(mktemp -d)" ios/Release/archive.sh CODE_SIGNING_ALLOWED=NO` to verify a generic arm64 device archive. This does not sign, install or upload the app.

The [privacy manifest](../ios/Nearside/PrivacyInfo.xcprivacy) declares no developer collection or required-reason APIs. Recheck [Apple's privacy definitions](https://developer.apple.com/app-store/app-privacy-details/) and the archive privacy report when changing dependencies or data access.

## CI workflows

| Workflow                                                   | Runs on                                                                                                                    | Purpose                                                                                                                                                                                                                        |
| ---------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [Checks](../.github/workflows/checks.yml)                  | Every pull request, every push to `main`, manually and as a release gate                                                   | Formatting, lint, frontend tests and build, release script tests, and Rust formatting, Clippy and tests on Linux                                                                                                               |
| [Windows integration](../.github/workflows/windows.yml)    | Pull requests and pushes to `main` that change desktop or shared code, and manually                                        | Recording test in WebView2, frontend tests, WinRT timeout tests, a [child process](../src-tauri/tests/receiver_process.rs) that exercises PIN, volume, video and shutdown over real pipes, and a development build in parallel |
| [Apple companion](../.github/workflows/ios.yml)            | Companion and shared transfer pull requests, and manually                                                                  | Unsigned archive, iPhone Duo simulator and Swift/Rust interoperability in parallel                                                                                                                                             |
| [Windows installer](../.github/workflows/installer.yml)    | Relevant pushes to `main`, pull requests that change packaging or the Rust toolchain, manually and for TestFlight releases | [Test builds](releasing.md#download-a-windows-test-build)                                                                                                                                                                      |
| [Internal TestFlight](../.github/workflows/testflight.yml) | Manually on `main`                                                                                                         | [Combined or iOS-only releases](releasing.md#internal-testflight)                                                                                                                                                              |
| [CI performance](../.github/workflows/performance.yml)     | Manually on `main`                                                                                                         | Job durations and cache hits                                                                                                                                                                                                   |

- Both release workflows require Checks for the same commit.
- To repeat a suite, use **Actions →** the workflow **→ Run workflow**. A manual Apple companion run does not upload to TestFlight.
- Pull requests restore shared caches from `main`. Windows integration runs on `main` refresh the Windows caches. Changes to Rust dependencies, toolchain configuration or the Apple workflow refresh its interoperability cache.
- Dependabot opens weekly pull requests with grouped minor and patch updates for npm, Cargo and GitHub Actions. It does not update `rust-toolchain.toml` or the installer image digest.

The **CI performance** report samples the last 30 completed runs in the repository. For each successful job of the other workflows, including Checks, it shows the latest and median duration, the slowest step in the latest run and exact Rust and receiver cache hits. Runs without cache instrumentation are excluded from hit rates. Job times include cache uploads and exclude queue time.

## Performance measurements

With a visible mirror, run this in PowerShell during idle, continuous scrolling and recording:

```powershell
./tests/windows/measure.ps1 -Samples 30
```

Add `-Summary` for the median, p95 and peak of each available counter. Compare the same device, scale and workload.

- The script samples Nearside and its descendants, including WebView2 and UxPlay.
- CPU is normalized across logical processors. Private memory is committed MiB. GPU is the busiest engine summed across those processes. Missing counters stay blank.
- It collects no screen content or command lines.

For live frame timing, see [Performance](user-guide.md#performance) in the user guide. For click-to-visible latency, see the [camera test](hardware-tests.md#latency).
