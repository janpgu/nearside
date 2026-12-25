<img src="assets/icon.svg" width="64" height="64" alt="">

# Nearside

A Windows 11 x64 experiment for viewing and controlling an unlocked iPhone in one window. You start Screen Mirroring on the phone. No iPhone app, jailbreak, Developer Mode, Apple ID, cloud account or stored phone passcode is required. Nearside cannot provide a private locked-phone session.

The app uses **Rust, Tauri 2, React and TypeScript**. The packaged [UxPlay](https://github.com/FDH2/UxPlay) process sends H.264 over a private pipe. WebView2 decodes it with WebCodecs and draws the picture inside Nearside. GStreamer handles audio. Rust manages the receiver, Bluetooth LE keyboard, touch digitizer and mouse, input mapping and focus checks.

**Hardware status** — On the Windows 11 test PC, iPhone Duo accepted direct touches on the outer screen. On the inner screen, typing, Home and the AssistiveTouch pointer worked, but the pointer could drift. Direct taps and drawing in Notes still failed with 0.4.2. On 0.5.0, **Precise** aimed accurately, but neither pointer mode registered clicks on either display. The revised 0.5.1 click sequence still needs a Duo hardware test. Physical sizing and latency remain unverified.

## Try it on Windows

1. **Install Nearside.** Close old copies of Nearside and UxPlay first. Run `Nearside-Setup-win-x64.exe`. The per-user installer includes the receiver and its libraries. Use a current [WebView2 runtime](https://developer.microsoft.com/microsoft-edge/webview2/) with H.264 decoding. Windows 11 normally includes it.
2. **Select Connect iPhone.** Nearside starts AirPlay and Bluetooth together. Use a trusted private network shared with the phone. Allow UxPlay on that network only. On the iPhone choose **Control Center → Screen Mirroring → Nearside**. Enter the displayed code if prompted. The picture appears automatically. After three rejected pairing attempts, stop the receiver and connect again for a new code.
3. **Pair once for control.** If prompted, select the PC name in iPhone **Settings → Bluetooth** and verify the pairing requests. The adapter needs the [LE peripheral role](https://learn.microsoft.com/uwp/api/windows.devices.bluetooth.bluetoothadapter.isperipheralrolesupported) and Windows must allow a local HID service. You can still mirror without Bluetooth.
4. **Approve your phone.** Enable **Settings → Accessibility → Zoom** on the phone and leave magnification at 1×. On iPhone Duo, enable [Share Zoom Across Displays](https://support.apple.com/en-ca/guide/iphone/iph3e2e367e/27/ios/27) and check Zoom on both screens. Start with **Zoom tap** and **Auto**. Confirm that the paired device shown is the phone you see, then choose **Allow & remember**. On later connections Nearside restores control when the same AirPlay sender and paired Bluetooth device are present, video is displayed and Nearside has focus.
5. **Switch windows freely.** Losing focus pauses control, releases a held press and discards queued input. The first click back in the picture goes to the phone. Use Alt+Tab or the title bar to return without tapping.
6. **Press Esc** to turn off input for this session. While control is enabled, resizing, folding or rotating releases held touches and pauses input until the new picture is mapped. Esc keeps input off through these changes. A lost or changed Bluetooth subscription stops control. Select **Enable input** to resume with the same approved phone. **Disconnect** ends video and Bluetooth. To remove future approval, choose **Forget control** on the welcome screen.

AirPlay and Bluetooth are independent. Nearside remembers one association in `%LOCALAPPDATA%\Nearside\control.json` as a digest of the AirPlay sender public key and Windows Bluetooth device ID, plus touch settings for portrait and landscape, tracked separately for a detected Duo inner display. A changed identity needs approval again. Forgetting control leaves system pairing intact. Each connection accepts one video stream. Nearside cannot detect every frozen picture. Stop input if the image stalls. There are no global keyboard hooks, network control API, recordings or content logs.

### Try Precise on the unfolded Duo

**Precise** sends the position, press, drag and release through one absolute Bluetooth mouse report. This avoids accumulating relative motion errors. It requires the iOS pointer and works independently of the Zoom digitizer. No cable or developer services are involved.

1. On the iPhone, enable **Settings → Accessibility → Touch → AssistiveTouch**. Turn off [Always Show Menu](https://support.apple.com/en-mide/guide/iphone/iph96b21954/27/ios/27) to hide the floating menu while a pointer device is connected. The pointer itself stays visible during use.
2. Unfold, connect and open Calculator. Press **Esc** in Nearside, change **Zoom tap** to **Precise**, leave rotation at **0°** and choose **Enable input** or **Allow & remember** after checking the phone name.
3. If **Re-pair Bluetooth** persists, iOS may have cached the previous report map. Forget the PC in iPhone Bluetooth settings and pair it again while Nearside is connected. Verify the pairing prompts and select **Precise** again. Both mouse subscriptions must belong to the same paired phone.
4. Hover over **7**, **9** and **0** before clicking. If the pointer moves in the wrong direction, **Ctrl+R** rotates the mapping by 90°. If it stays still or misses the digits, press **Esc**. Windows can confirm delivery to Bluetooth but cannot confirm where iOS placed the pointer.
5. Click one digit once. **Pointer release sent** means Windows sent the button-up report. Check that the digit appeared exactly once. If it did, check a drag, folding and unfolding. Nearside remembers Precise for both orientations of the detected inner display, with a separate rotation correction for each. Existing outer display settings are preserved.

If the pointer moves but clicks do nothing, check [the button assignment](https://support.apple.com/en-gb/111775) under **AssistiveTouch → Devices → your PC → Button 1**. If only **Customize Additional Buttons…** appears, confirm AssistiveTouch is on and Nearside shows **Precise** with input active. Tap that option on the phone and click once inside the mirror when prompted. If iOS recognizes the button, select **Single-Tap**.

If you upgraded from before 0.5.0 without pairing again, a [cached Bluetooth report map](https://github.com/onehumanbeing/esp32-iphone-agent/issues/203) is another possibility. The 0.5.1 update itself keeps the 0.5.0 report map. If input gets stuck, disconnect Nearside to end the Bluetooth session.

### Match the device screen

The installed app sizes the picture from the AirPlay frame and keeps its proportions during edge and corner drags. A new frame size triggers a new fit. Maximize and Windows Snap can leave margins. Choose the ruler in the header to set up **physical size**.

- **iPhone Duo** uses the frame proportions to estimate which [display](https://support.apple.com/en-us/148588) is active. The rectangular diagonals are 5.36″ closed and 7.58″ open. Use the manual Outer or Inner setting if detection misses. AirPlay can pad the picture or keep the same frame through a fold. The app cannot detect those changes reliably.
- **Other devices** start fitted to the desktop unless the frame resembles a Duo. Select an [iPad preset](https://www.apple.com/ipad/compare/) or enter the rectangular screen diagonal in inches under **Other screen**. The frame alone cannot identify physical size.
- **Calibrate once** by matching the line to a real ruler and selecting **Apply size**. The starting density is a Windows estimate or 96 ppi when unavailable. The app saves the display choice locally under a digest of the AirPlay sender key and the calibration by Windows display name and resolution. Recheck after swapping monitors.
- **1:1** restores the physical size of the lit screen, excluding the bezel and controls. The percentage shows the current scale relative to that size. The window fits the available desktop if the device is larger. Very small windows may have margins to keep controls accessible.

### Moving from the manual build

Test a new mirroring session, audio, a tap and typing with the old receiver closed. A new firewall prompt or AirPlay PIN is expected. The installed receiver keeps its key and plugin cache in `%LOCALAPPDATA%\Nearside\Receiver`. Setup does not import old keys or change firewall rules.

If you installed MSYS2 only for Nearside, back up anything you want to keep under `C:\msys64`, especially `home`, then uninstall MSYS2 through **Settings → Apps → Installed apps**. The UCRT64 tools and packages from the manual build live inside that installation. Keep shared developer tools if other projects use them. To remove Nearside itself, choose **Forget control** if you want to clear approval, close the app and uninstall it from the same page. Local data survives reinstalls.

## Hardware checks

- **Duo inner display.** A [physical Duo report](https://github.com/RayrenSX/iPhoneMirror/issues/97#issuecomment-7066222567) describes selecting a separate touch surface for each display through Apple's developer services. Nearside's Bluetooth touch reports have no display selector. Screen routing remains a hypothesis for the missing touches. Home and keyboard commands work independently of touch coordinates.
- Connect twice. Check for one window, audio, automatic video and control on the second connection. Try another sender or another Bluetooth subscriber, then repeat after **Forget control**. Each should require explicit approval. Confirm that disconnecting stops the receiver.
- Click **7**, **9** and **÷** in Calculator, then test basic US-layout typing with Shift, arrows, space, Enter and Backspace in a blank note. Try a long press, drag and wheel swipe. **Home** sends the consumer Menu usage once and **App switcher** twice. Both need a consumer subscription. iOS behavior may vary.
- If the PC is missing from iPhone Bluetooth settings, check that the desktop's external Wi-Fi/Bluetooth antenna is attached, even on Ethernet. Connecting the antenna resolved discovery on the test PC. Keep one instance of Nearside open and check **Settings → Accessibility → Touch → AssistiveTouch → Devices → Bluetooth Devices**.
- If the iPhone says **Connected** but Nearside still asks you to select the PC, check for a second entry with the PC's name in **Settings → Bluetooth**. Both entries may need pairing. Only accept requests you can verify on your own devices.
- Nearside publishes the [Bluetooth HID profile’s Battery Service](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/hogp_v1-2_1777405843/HOGP_v1.2/out/en/index-en.html) where supported. Its fixed 100% represents the externally powered virtual accessory. Nearside reads neither device’s battery. If Windows blocks the Battery Service, Nearside still attempts HID alone.
- **Auto** maps the entire decoded frame. The picture ratio selector only adjusts input mapping. Nearside's own margins always ignore clicks. If the video includes black bars, press **Esc** and choose the phone's portrait ratio to exclude those bars. Use **11 × 16** for a wider display, **9 × 19.5** for a tall display or **9 × 16** for a classic widescreen display. The presets assume a centered, uncropped picture.
- Check the size against the device at 100% and 150% Windows display scaling. Try folding, unfolding, rotating and moving to another monitor. Shrink and enlarge Nearside, maximize it, then restore it. Check that the picture stays visible without the pairing screen and that center and corner taps still land correctly. Repeat after **Esc** and verify input stays off. Fold during a drag and verify that it ends. Repeat with the phone held both ways.
- In **Zoom tap**, if taps land opposite the intended target, use the curved arrow or **Ctrl+R** with the mirror focused. Nearside remembers that direction for the current view. The frame dimensions distinguish portrait and landscape but cannot identify a 180° turn. Landscape defaults to **Top right**.
- To test direct touch, check that the toolbar says **Zoom tap**. Click a Calculator digit near the center. **Touch sequence sent** appears after Windows reports the final clear. iOS does not tell Nearside which screen received the touch or whether it acted on it.
- To separate missed taps from misplaced ones, use a blank note with [Markup](https://support.apple.com/guide/iphone/draw-and-handwrite-with-markup-iph893c6f8bf/27/ios/27). Confirm a finger can draw, then drag across the center of the mirror on each display. Check for a stroke anywhere, including after rotating. No screen data or coordinates are logged.
- For a relative mouse fallback, try **Pointer** with [AssistiveTouch](https://support.apple.com/en-us/111775) enabled. Move within the picture and click where the **iPhone pointer** lands. Relative movement and acceleration can separate the two cursors.
- Alt+Tab out during a drag, type into a PC app, then click a digit in the mirror. Verify the drag ends, typing stays local and the digit registers exactly once. Repeat after Esc, Bluetooth loss, a second subscriber or ending mirroring. Verify that focus alone cannot restart a disabled session. Check Windows build, adapter/driver, iPhone model, iOS version and receiver version when reporting results.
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

Use **Start UxPlay…** in an unbundled build and select `uxplay.exe`. This developer workflow uses a separate renderer and a Windows DWM thumbnail. It displays the PIN in the UxPlay console. Choose **Attach UxPlay**, **Start Bluetooth** and **Enable input** manually. Stop it with Ctrl+C. This revision includes mDNS discovery. Nearside looks for the UCRT64 runtime under the MSYS2 root when launching this build. If the receiver exits or you built elsewhere, run it directly in UCRT64 and use **Attach UxPlay**.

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

Nearside uses the [MIT license](LICENSE). Its HID descriptor adapts [IceScreenTouch](https://github.com/shinplaster/IceScreenTouch/blob/7d30b0f4ee1bbde677146929659a29b0752cac09/docs/ARCHITECTURE.md) by Shin-plaster ([notice](THIRD-PARTY-NOTICES.txt)). The touch sequence follows [TouchPlayer](https://github.com/shinplaster/IceScreenTouch/blob/7d30b0f4ee1bbde677146929659a29b0752cac09/src/IceScreenTouch.Core/TouchPlayer.cs) and [TouchGestureEngine](https://github.com/shinplaster/IceScreenTouch/blob/7d30b0f4ee1bbde677146929659a29b0752cac09/src/IceScreenTouch.Core/TouchGestureEngine.cs). It uses contact 0, lifts at the final position and clears all contacts. Normal taps have a 70 ms minimum hold and 25 ms minimum gap. Cancellation releases immediately. The [iOS 27 hardware report](https://github.com/onehumanbeing/esp32-iphone-agent/issues/277) used different hardware. Zoom acceptance can change with iOS.

Precise adapts the [absolute mouse report](https://github.com/xhoantran/iphone-use/blob/bc0fe36e78ec5a3af095c813574e3a8b7bbea4dd/Sources/iPhoneUse/HIDReportMap.swift) and [click timing](https://github.com/xhoantran/iphone-use/blob/bc0fe36e78ec5a3af095c813574e3a8b7bbea4dd/Sources/iPhoneUse/Input.swift) from iPhone Use by NewWave AI ([MIT notice](THIRD-PARTY-NOTICES.txt)). Precise waits 60 ms after positioning. Both pointer modes hold a click for at least 80 ms unless interrupted. Each mode releases its own button and retries a failed release once.

The installer includes [UxPlay](https://github.com/FDH2/UxPlay/blob/026f9ba0a59d41002958e32f594c50d4be12c687/LICENSE) as a separate GPLv3 process. The [Windows patch](packaging/windows/uxplay.patch) reads a random per-launch PIN from a private stdin pipe, limits failed attempts, checks for parent exit and supplies the sender key and framed H.264 to Nearside through a private output pipe. Receiver logs are discarded. The PIN stays out of command arguments and files. Its runtime libraries remain separate DLLs. See `receiver/licenses` in the installation for component notices.

Next experiment after reliable control is user-triggered text and image transfer with local pairing, Shortcuts and Full Keyboard Access. First check typing conflicts and permission prompts. Screenshots, edge control, files, notifications, media and battery are later research.


