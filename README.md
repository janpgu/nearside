<img src="assets/icon.svg" width="64" height="64" alt="">

# Nearside

A Windows 11 x64 experiment for viewing and controlling an unlocked iPhone. Start Screen Mirroring yourself. Nearside displays a running [UxPlay](https://github.com/FDH2/UxPlay) window through [Windows desktop composition](https://learn.microsoft.com/windows/win32/dwm/thumbnail-ovw) and presents the PC as a Bluetooth LE keyboard, touch digitizer and mouse.

No iPhone app, jailbreak, Developer Mode, Apple ID, cloud account or stored phone passcode is required by this design. It does not provide a private locked-phone session.

The current app uses **Rust, Tauri 2, React and TypeScript**. Rust owns the live DWM thumbnail, Windows Bluetooth services, input mapping and focus checks. The webview renders controls and passes local input events in physical pixels. Video stays in the Windows compositor.

**Hardware status** — Mirroring, Bluetooth pairing, taps and typing have worked on a Windows 11 PC with an external UxPlay 1.74 build. The new installer, reconnection, gestures, rotation and latency still need Windows hardware checks.

## Try it on Windows

1. **Run `Nearside-Setup-win-x64.exe`.** Close old copies of Nearside and UxPlay first. Setup installs for your user and opens Nearside. Choose **Start receiver**. A four-digit AirPlay code appears in Nearside. UxPlay, GStreamer and the codecs are included. Stock Windows 11 includes [WebView2](https://learn.microsoft.com/microsoft-edge/webview2/concepts/distribution). If it was removed, [restore the runtime](https://developer.microsoft.com/microsoft-edge/webview2/).

2. **Attach video.** Use a trusted private network shared with the phone. Allow UxPlay on that network only. On the iPhone choose **Control Center → Screen Mirroring → Nearside**. If prompted, enter the code shown in Nearside. The same code works across retries. After three rejected pairing attempts, choose **Stop receiver** then **Start receiver** for a fresh code. Once video appears, choose **Attach UxPlay**. Keep the receiver restored. Resizing or replacing the receiver can require reattaching. Nearside cannot detect a frozen stream or a change of sender within the same window.

3. **Pair for control.** Choose **Start Bluetooth** and allow about three seconds for Windows to start advertising. When Nearside shows the PC name, select it in iPhone **Settings → Bluetooth** and verify the pairing prompts. If advertising fails, check the status and Windows error shown in Nearside. The adapter must support the [LE peripheral role](https://learn.microsoft.com/uwp/api/windows.devices.bluetooth.bluetoothadapter.isperipheralrolesupported) and Windows must allow a local HID service. Mirroring works independently of Bluetooth.

4. **Try a tap.** Enable **Settings → Accessibility → Zoom** on the phone and leave magnification at 1×. Start with **Zoom tap**, **Portrait** and **Full frame**. Check that the paired name matches the phone you see. AirPlay and Bluetooth are independent. Choose **Enable input** and click **7**, **9** and **÷** in Calculator to test the left, center and right columns. Try basic US-layout typing with Shift, arrows, space, Enter and Backspace in a blank note.

5. **Test gestures** on a non-sensitive screen. Hold for a long press, drag to swipe, and use the wheel for short vertical swipes. **Home** sends the consumer Menu usage once and **App switcher** sends it twice. Both need a consumer subscription. iOS behavior may vary.

6. **Switch windows freely.** Once enabled, input pauses when Nearside loses focus. A held press is released and queued input is discarded. Returning to Nearside resumes control, including the first click inside the picture. Click the title bar or use Alt+Tab to return without tapping the phone.

7. **Stop with Esc** or turn off the input switch. Resizing, losing the receiver or changing Bluetooth subscriptions also requires enabling input again. **Stop Bluetooth** ends advertising. To end mirroring, choose **Detach → Stop receiver** or close Nearside. Only the receiver started by the installed app is managed this way. Nearside has no global keyboard hooks, network control API, recording or content logs.

### Moving from the manual build

Test a new mirroring session, audio, a tap and typing with the old receiver closed. A new firewall prompt or AirPlay PIN is expected. The installed receiver keeps its key and plugin cache in `%LOCALAPPDATA%\Nearside\Receiver`. Setup does not import old keys or change firewall rules.

If you installed MSYS2 only for Nearside, back up anything you want to keep under `C:\msys64`, especially `home`, then uninstall MSYS2 through **Settings → Apps → Installed apps**. The UCRT64 tools and packages from the manual build live inside that installation. Keep shared developer tools if other projects use them. To remove Nearside itself, close both programs and uninstall Nearside from the same page. This preserves the private receiver data for reinstalls.

## Hardware checks

- If the PC is missing from iPhone Bluetooth settings, check that the desktop's external Wi-Fi/Bluetooth antenna is attached, even on Ethernet. Connecting the antenna resolved discovery on the test PC. Keep one instance of Nearside open and check **Settings → Accessibility → Touch → AssistiveTouch → Devices → Bluetooth Devices**.
- **Started** means Windows accepted the broadcast. **Partial** means Windows omitted some data. Neither confirms the iPhone received it. If the iPhone says **Connected** but Nearside still shows **No subscribers**, check for a second entry with the PC's name in **Settings → Bluetooth**. Both entries may need pairing. Only accept requests you can verify on your own devices.
- Nearside publishes the [Bluetooth HID profile’s Battery Service](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/hogp_v1-2_1777405843/HOGP_v1.2/out/en/index-en.html) where supported. Its fixed 100% represents the externally powered virtual accessory. Nearside reads neither device’s battery. If Windows blocks the Battery Service, Nearside still attempts HID alone.
- **Full frame** maps the entire UxPlay video window. Nearside's own margins always ignore clicks. If UxPlay itself adds black bars, press **Esc** and choose the phone's portrait ratio to exclude those bars. Use **11 × 16** for a wider display, **9 × 19.5** for a tall display or **9 × 16** for a classic widescreen display. The presets assume a centered, uncropped picture.
- Test center and corner targets again after resizing Nearside. After rotating the phone, disarm and choose **Top left** or **Top right** according to the physical top edge.
- If Zoom taps fail, try **Pointer** with [AssistiveTouch](https://support.apple.com/en-us/111775) enabled. Move within the picture and click where the **iPhone pointer** lands. Relative movement and acceleration can separate the two cursors.
- Alt+Tab out during a drag, type into a PC app, then click a digit in the mirror. Verify the drag ends, typing stays local and the digit registers exactly once. Repeat after Esc, Bluetooth loss, a second subscriber or closing UxPlay. Verify that focus alone cannot restart a disabled session. Check Windows build, adapter/driver, iPhone model, iOS version and receiver version when reporting results.
- Film the mouse and mirror together at 120 fps. Count frames from click to visible change over 20 taps and report median and p95. **Under 150 ms** is a goal.

<details>
<summary>Optional external receiver for development builds only (MSYS2 UCRT64)</summary>

```bash
pacman -S --needed git mingw-w64-ucrt-x86_64-{gcc,cmake,ninja,pkgconf,libplist,openssl,gstreamer,gst-plugins-base,gst-plugins-good,gst-plugins-bad,gst-libav}
git clone https://github.com/FDH2/UxPlay.git
cd UxPlay
git checkout --detach 026f9ba0a59d41002958e32f594c50d4be12c687
cmake -S . -B build -G Ninja
cmake --build build
cd build
```

Use **Start UxPlay…** in an unbundled build and select `uxplay.exe`. This developer workflow displays the PIN in the UxPlay console. Stop it with Ctrl+C. This revision includes mDNS discovery. Nearside looks for the UCRT64 runtime under the MSYS2 root when launching this build. If the receiver exits or you built elsewhere, run it directly in UCRT64 and use **Attach UxPlay**.

```bash
./uxplay.exe -n Nearside -nh -pin -key -nofreeze -vs d3d11videosink -vsync no
```

UxPlay manages its own pairing key and terminal output.

</details>

## Development

On Windows install Node.js 24, stable Rust with the MSVC toolchain and the [Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/). No .NET SDK is needed for the current app.

```sh
npm ci
npm run tauri dev
# For a release, stop the dev process and run
npm run tauri build -- --no-bundle
```

The Windows executable is under `src-tauri/target/release`. The app uses a bundled frontend in release builds. The Vite server runs only for local development.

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

The Rust logic tests and frontend checks run on Linux. For a Windows GNU cross-build, install MinGW-w64, add the Rust target `x86_64-pc-windows-gnu`, build the frontend and run `cargo build --locked --release --features custom-protocol --target x86_64-pc-windows-gnu` in `src-tauri`. Include the matching x64 WebView2 loader if the executable imports it. To run the fallback with the .NET 10 SDK use `dotnet run --project reference/dotnet/src/Nearside` from the repository root.

### Build the Windows installer on Linux

With Node.js 24, stable Rust and the Windows GNU target installed, run `npm ci` and `packaging/windows/build.sh` from the repository root. The Debian build host needs Python 3.11+, MinGW-w64 GCC/G++ with UCRT support, CMake, Make, pkg-config, NASM, curl, GNU tar, patch, xz, zstd, NSIS 3.11 and 7-Zip. The script verifies [pinned inputs](packaging/windows/inputs.sha256), builds UxPlay and a shared FFmpeg with H.264, AAC and ALAC decoding, checks DLL imports, and compares the extracted installer with its staging directory. Set `NEARSIDE_CACHE` to reuse downloaded archives.

The unsigned installer in `artifacts/` installs under `%LOCALAPPDATA%\Programs\Nearside` and creates a Start menu shortcut. Test on a clean Windows 11 x64 machine without MSYS2 before distribution. Check that no terminal opens, try a wrong code then retry with the displayed code, and verify audio, video and input. Close Nearside, confirm its receiver exits and test restarting and uninstalling. For redistribution, provide the matching `Nearside-Receiver-Sources.zip` alongside the installer and review licensing and signing before release.

## Licenses

Nearside uses the [MIT license](LICENSE). Its HID descriptor adapts [IceScreenTouch](https://github.com/shinplaster/IceScreenTouch/blob/7d30b0f4ee1bbde677146929659a29b0752cac09/docs/ARCHITECTURE.md) by Shin-plaster ([notice](THIRD-PARTY-NOTICES.txt)). The [iOS 27 hardware report](https://github.com/onehumanbeing/esp32-iphone-agent/issues/277) used different hardware. Zoom acceptance can change with iOS. The installer includes [UxPlay](https://github.com/FDH2/UxPlay/blob/026f9ba0a59d41002958e32f594c50d4be12c687/LICENSE) as a separate GPLv3 process. The [Windows patch](packaging/windows/uxplay.patch) reads a random per-launch PIN from a private stdin pipe, limits failed attempts, and checks for parent exit. Nearside discards receiver output. The PIN stays out of command arguments and files. Its runtime libraries remain separate DLLs. See `receiver/licenses` in the installation for component notices.

Next experiment after reliable control is user-triggered text and image transfer with local pairing, Shortcuts and Full Keyboard Access. First check typing conflicts and permission prompts. Screenshots, edge control, files, notifications, media and battery are later research.


