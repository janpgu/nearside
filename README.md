<img src="assets/icon.svg" width="64" height="64" alt="">

# Nearside

A Windows 11 x64 experiment for viewing and controlling an unlocked iPhone in one window. You start Screen Mirroring on the phone. No iPhone app, jailbreak, Developer Mode, Apple ID, cloud account or stored phone passcode is required. Nearside cannot provide a private locked-phone session.

The app uses **Rust, Tauri 2, React and TypeScript**. The packaged [UxPlay](https://github.com/FDH2/UxPlay) process sends H.264 over a private pipe. WebView2 decodes it with WebCodecs and draws the picture inside Nearside. GStreamer handles audio. Rust manages the receiver, Bluetooth LE keyboard, touch digitizer and mouse, input mapping and focus checks.

**Hardware status** — On the Windows 11 test PC, **Precise** clicks and scrolling worked on the iPhone Duo with AssistiveTouch on. Clicks worked folded and unfolded. **Zoom tap** worked only on the outer display. Window restoration, physical sizing and latency still need device tests.

## Try it on Windows

1. **Install Nearside.** Close old copies of Nearside and UxPlay first. Run `Nearside-Setup-win-x64.exe`. The per-user installer includes the receiver and its libraries. Use a current [WebView2 runtime](https://developer.microsoft.com/microsoft-edge/webview2/) with H.264 decoding. Windows 11 normally includes it.
2. **Select Connect iPhone.** Nearside starts AirPlay and Bluetooth together. Use a trusted private network shared with the phone. Allow UxPlay on that network only. On the iPhone choose **Control Center → Screen Mirroring → Nearside**. Enter the displayed code if prompted. The picture appears automatically. After three rejected pairing attempts, stop the receiver and connect again for a new code.
3. **Pair once for control.** Choose **Pair iPhone** if shown. Select the PC name in iPhone **Settings → Bluetooth** and verify the pairing requests. The adapter needs the [LE peripheral role](https://learn.microsoft.com/uwp/api/windows.devices.bluetooth.bluetoothadapter.isperipheralrolesupported) and Windows must allow a local HID service. You can still mirror without Bluetooth.
4. **Set up control.** New connections default to **Precise**. Turn on **Settings → Accessibility → Touch → AssistiveTouch** on the iPhone. Leave the button assignments alone. Open **Set up control** if the pairing panel is closed. Confirm that the paired device is the mirrored phone, then choose **Allow & remember**. On later connections Nearside restores control when the same AirPlay sender and paired Bluetooth device are present, video is displayed and Nearside has focus.
5. **Switch windows freely.** Losing focus pauses control, releases a held press and discards queued input. The first click back in the picture goes to the phone. Use Alt+Tab or the title bar to return without tapping.
6. **Press Esc** to turn off input for this session. While control is enabled, resizing, folding or rotating releases held touches and pauses input until the new picture is mapped. Esc keeps input off through these changes. A lost or changed Bluetooth subscription stops control. Select **Enable input** to resume with the same approved phone. **Disconnect** ends video and Bluetooth. To remove future approval, open **Connection help** (?) on the welcome screen and choose **Forget control**.

AirPlay and Bluetooth are independent. Nearside remembers one association in `%LOCALAPPDATA%\Nearside\control.json` as a digest of the AirPlay sender public key and Windows Bluetooth device ID, plus touch settings for portrait and landscape, tracked separately for a detected Duo inner display. A changed identity needs approval again. Forgetting control leaves system pairing intact. Each connection accepts one video stream. Nearside cannot detect every frozen picture. Stop input if the image stalls. There are no global keyboard hooks, network control API, recordings or content logs.

## Universal Clipboard (experimental)

Transfer one item at a time with the bundled app and an approved, focused mirror. The clipboard button appears next to **App switcher** when input is active. There is no background clipboard monitor. Apple Shortcuts setup is manual. Start with harmless text.

| In the focused mirror | Action |
| --- | --- |
| Ctrl+Shift+V | Send the current Windows clipboard to **From PC** |
| Ctrl+Shift+C | Get the current iPhone clipboard through **To PC**, replacing the Windows clipboard |
| Ctrl+C or Ctrl+V | Copy or paste on the iPhone using its Bluetooth keyboard |

Copy first, transfer second, then paste once the Shortcut finishes. A successful send means the data left Nearside. It cannot confirm iOS permission prompts or a completed paste.

**Duo test results** — Manual text transfers worked both ways. Full Keyboard Access intercepted Space and failed to trigger **From PC** in Notes. With 0.7.2, both AssistiveTouch buttons could be assigned and **From PC** ran automatically. Automatic **To PC** and images still need testing.

**Paste prompts** — On the Duo, Ctrl+V prompted across apps on 0.7.2 and still prompted after the [Command-V](https://developer.apple.com/documentation/uikit/uipasteboard) timing change in 0.7.3. Selecting **Paste** from the text menu in Notes worked without prompting. Check the destination app before approving. Nearside never answers permission prompts.

To compare paste methods, open **Universal Clipboard → Ctrl+V method**. The default is **Command + V**. **Keyboard Paste** sends the [dedicated Paste key](https://developer.apple.com/documentation/uikit/uikeyboardhidusage/keyboardpaste). **Consumer Paste** sends [AC Paste](https://usb.org/sites/default/files/hut1_4.pdf#page=133) through the consumer controls. Both are experimental and iOS may ignore them. The choice lasts for the active control session. It affects only Ctrl+V. Nearside never tries a second method automatically.

For each method, close the panel, transfer a different short phrase with Ctrl+Shift+V and press Ctrl+V once in an empty note. Check for a single paste, a permission prompt or no response.

### Pair Shortcuts once

1. Open **Universal Clipboard**. Choose the private IPv4 address of the PC adapter on the same subnet as the iPhone. If Windows asks, allow Nearside only on your trusted private network. Keep the mirror focused. If a firewall prompt interrupts pairing, retry afterward.
2. On iPhone, create **From PC** in Shortcuts. Add [Run Script Over SSH](https://matthewcassinelli.com/actions/run-script-over-ssh/) with the shown PC address, port `48371`, user `nearside`, authentication **SSH Key** and script `get`. Use an [Ed25519 key](https://rosemaryorchard.com/blog/shortcuts-adds-support-for-ssh-keys/). Leave Input empty. No Windows account password or Windows SSH service is needed.
3. Select **Start pairing** in Nearside, then run that single action within 90 seconds. Verify the PC host fingerprint on the phone before trusting it. On the PC compare the displayed phone fingerprint with **SSH Key → SHA256** in the Shortcut and approve only an exact match within two minutes. Pairing sends a fixed sample. It cannot read either clipboard.
4. Review any [Shortcuts permissions](https://support.apple.com/guide/shortcuts/adjust-privacy-settings-apd961a4fc65/ios) for the local network, scripts and clipboard. If iOS restricts scripts, review [Apple's advanced settings](https://support.apple.com/guide/shortcuts/apdfeb05586f/ios). Only run actions you trust. Stop on any unexpected key change.

### Complete the two Shortcuts

- **From PC** (text first) — After `get`, add **Base64 Encode**, change it to **Decode**, then **Get Text from Input** and **Copy to Clipboard** with **Local Only** enabled. Copy a short sentence on Windows. Press Ctrl+Shift+V in the mirror and run From PC within 45 seconds. Once it finishes, paste into a blank note.
- **Add images** — After Decode, use **If** on the original SSH result as text. If it begins with `iVBORw0KGgo`, use **Get Images from Input** on the decoded file. Otherwise use **Get Text from Input** on that file. End If and copy the **If Result**. The prefix identifies the PNG sent by Nearside.
- **To PC** — Create a second Shortcut with **Get Clipboard → Base64 Encode → Run Script Over SSH**. Choose no line breaks. Reuse the same host, port, user and SSH key. Set the script to just `put` and the SSH **Input** field to the encoded result. Never put clipboard data in the script. Copy on iPhone, press Ctrl+Shift+C in the mirror, then run To PC within 45 seconds. Wait for **Copied to Windows** before switching apps.

### Optional Shortcut triggers

Transfers default to manual. Enabling one trigger replaces the other. Turn off the active checkbox to return to manual operation without losing the pairing.

**AssistiveTouch buttons (experimental)**

1. Leave Full Keyboard Access off. In Nearside open **Universal Clipboard → AssistiveTouch buttons**. On the iPhone, go to [Settings → Accessibility → Touch → AssistiveTouch → Devices](https://support.apple.com/en-us/111775) and select the PC. Keep Button 1 for normal taps.
2. Tap **Customize Additional Buttons** on the phone. Only while iPhone waits for a button, click **From PC · Button 2** in Nearside. Select **From PC** under Shortcuts on the phone. Repeat for **To PC · Button 3**. If the buttons already appear, edit their assignments directly. Skip this setup if you use either button for another action.
3. Check **Use assigned buttons** only after mapping both. Nearside now sends a virtual mouse button when you start a transfer. In Notes, check Space, arrows and both transfer hotkeys. If the Shortcut doesn't run, launch it manually within 45 seconds. If iOS doesn't offer Shortcuts, leave automation off.

**Sent over Bluetooth** confirms that Windows accepted the press and release. Wait for the action list on the iPhone before continuing. If the prompt stays open, check whether Buttons 2 and 3 are already listed under the PC. Leave automation off if iOS ignores the buttons. In Precise mode the buttons use the same Bluetooth mouse as normal clicks, at the last pointer position or the center before the first movement.

**Keyboard automation** remains available for existing setups. In [Full Keyboard Access](https://support.apple.com/guide/iphone/control-iphone-with-an-external-keyboard-ipha4375873f/ios) → Commands, select From PC and use Nearside's Ctrl+Shift+8 assignment button while iPhone waits for keys. Repeat for To PC with Ctrl+Shift+9. Select **Use assigned keys**. If Space or arrow keys stop working, uncheck it and turn off Full Keyboard Access.

**Limits and privacy.** The app accepts UTF-8 text, PNG and JPEG up to 8 MiB, 16 megapixels and 8192 pixels per side. Convert HEIC to PNG or JPEG in To PC before encoding. Windows text takes precedence when both formats exist. Verify Unicode, newlines and a small screenshot in both directions. Check that switching away, Esc, a fold or a disconnect cancels a waiting transfer. Already sent bytes cannot be recalled.

Nearside opens one temporary SSH connection with [russh](https://docs.rs/russh/) on the selected interface. It accepts only the expected verb and never runs a shell or forwards ports. The Shortcuts key is bound to the approved AirPlay and Bluetooth pair. [Windows DPAPI](https://learn.microsoft.com/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata) protects the host key and binding under `%LOCALAPPDATA%\Nearside`. Nearside neither saves nor logs clipboard contents. Other apps with clipboard access may still see them. **Forget clipboard pairing** removes the binding. **Forget control** removes both approvals. If the PC address changes, update both Shortcuts and pair again.

## Use Precise on both Duo displays

The bottom bar has **Home**, **App switcher**, a **Control** switch and **Control settings** (sliders). You can change modes while connected. Select **Precise** and **Apply changes** to update the current view. With input off, use **Enable input**. Nearside keeps your saved choices for each display and orientation. Once you choose Precise, new views use it automatically. Set **Picture ratio** to **Auto** for an uncropped frame.

- To hide the floating menu, turn off [Always Show Menu](https://support.apple.com/en-mide/guide/iphone/iph96b21954/27/ios/27) while leaving **AssistiveTouch** on. The pointer remains visible during use.
- In Calculator, hover over **7**, **9** and **0**. Start at **0°** and use **Ctrl+R** to rotate the mapping by 90° if needed. Click one digit and check that it appears exactly once. Repeat on the other display.
- If the pointer moves but clicks do nothing, check the main **AssistiveTouch** switch first. Hover over **Input active** just after clicking to check for **Pointer release sent**. This confirms Windows sent the release. Only the phone can show whether the click took effect.
- In a long Settings list, turn the wheel down to reveal later items. Scroll quickly, reverse direction and switch windows. Check that scrolling stops and no row opens. Repeat folded and unfolded. Precise combines fractional motion and sends bursts as evenly spaced wheel steps. iOS offers [Scrolling Speed](https://support.apple.com/en-gb/guide/iphone/iphec6e1e60b/27/ios/27) under **Settings → Accessibility → Pointer Control**.
- **Upgrading from 0.5.3 to 0.6.0** keeps the Bluetooth profile unchanged. Use the existing pairing. If scrolling still fails, the pointer stops working or **Re-pair Bluetooth** persists, iOS may have [cached the old report map](https://github.com/onehumanbeing/esp32-iphone-agent/issues/203). Forget the PC in iPhone Bluetooth settings and pair it again with Nearside running. Verify the pairing prompts and reselect **Precise** if prompted.

### Match the device screen

The installed app sizes the picture from the AirPlay frame and keeps its proportions during edge and corner drags. Nearside saves the window position and manual scale in `%LOCALAPPDATA%\Nearside\window.json` after a move or resize. The scale follows the phone through folds and rotations within the available desktop. **Apply size** and **1:1** clear the manual scale. Maximize and Windows Snap can leave margins. Choose the ruler in the header to set up **physical size**.

- **iPhone Duo** uses the frame proportions to estimate which [display](https://support.apple.com/en-us/148588) is active. The rectangular diagonals are 5.36″ closed and 7.58″ open. Use the manual Outer or Inner setting if detection misses. AirPlay can pad the picture or keep the same frame through a fold. The app cannot detect those changes reliably.
- **Other devices** start fitted to the desktop unless the frame resembles a Duo. Select an [iPad preset](https://www.apple.com/ipad/compare/) or enter the rectangular screen diagonal in inches under **Other screen**. The frame alone cannot identify physical size.
- **Calibrate once** by matching the line to a real ruler and selecting **Apply size**. The starting density is a Windows estimate or 96 ppi when unavailable. The app saves the display choice locally under a digest of the AirPlay sender key and the calibration by Windows display name and resolution. Recheck after swapping monitors.
- **1:1** restores the physical size of the lit screen, excluding the bezel and controls. The percentage shows the current scale relative to that size. The window fits the available desktop if the device is larger. Very small windows may have margins to keep controls accessible.

### Moving from the manual build

Test a new mirroring session, audio, a tap and typing with the old receiver closed. A new firewall prompt or AirPlay PIN is expected. The installed receiver keeps its key and plugin cache in `%LOCALAPPDATA%\Nearside\Receiver`. Setup does not import old keys or change firewall rules.

If you installed MSYS2 only for Nearside, back up anything you want to keep under `C:\msys64`, especially `home`, then uninstall MSYS2 through **Settings → Apps → Installed apps**. The UCRT64 tools and packages from the manual build live inside that installation. Keep shared developer tools if other projects use them. To remove Nearside itself, choose **Forget control** if you want to clear approval, close the app and uninstall it from the same page. Local data survives reinstalls.

## Hardware checks

- **Duo inner display.** Precise sends position, press, drag and release through one absolute Bluetooth mouse report. The separate Zoom tap digitizer has no display selector. A [physical Duo report](https://github.com/RayrenSX/iPhoneMirror/issues/97#issuecomment-7066222567) describes selecting a touch surface through Apple's developer services. Nearside uses Bluetooth and requires no developer services.
- Connect twice. Check for one window, audio, automatic video and control on the second connection. Try another sender or another Bluetooth subscriber, then repeat after **Forget control**. Each should require explicit approval. Confirm that disconnecting stops the receiver.
- Click **7**, **9** and **÷** in Calculator, then test basic US-layout typing with Shift, arrows, space, Enter and Backspace in a blank note. Try a long press, a drag and scrolling in both directions. **Home** sends the consumer Menu usage once and **App switcher** twice. Both need a consumer subscription. iOS behavior may vary.
- If the PC is missing from iPhone Bluetooth settings, check that the desktop's external Wi-Fi/Bluetooth antenna is attached, even on Ethernet. Connecting the antenna resolved discovery on the test PC. Keep one instance of Nearside open and check **Settings → Accessibility → Touch → AssistiveTouch → Devices → Bluetooth Devices**.
- If the iPhone says **Connected** but Nearside still asks you to select the PC, check for a second entry with the PC's name in **Settings → Bluetooth**. Both entries may need pairing. Only accept requests you can verify on your own devices.
- Nearside publishes the [Bluetooth HID profile’s Battery Service](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/hogp_v1-2_1777405843/HOGP_v1.2/out/en/index-en.html) where supported. Its fixed 100% represents the externally powered virtual accessory. Nearside reads neither device’s battery. If Windows blocks the Battery Service, Nearside still attempts HID alone.
- **Auto** maps the entire decoded frame. The picture ratio selector only adjusts input mapping. Nearside's own margins always ignore clicks. If the video includes black bars, open **Control settings** and choose the phone's portrait ratio to exclude those bars. Use **11 × 16** for a wider display, **9 × 19.5** for a tall display or **9 × 16** for a classic widescreen display. The presets assume a centered, uncropped picture.
- Check the size against the device at 100% and 150% Windows display scaling. Try folding, unfolding, rotating and moving to another monitor. Resize and move Nearside, then close, reopen and reconnect. Verify the position and scale return. Try disconnecting the second monitor before relaunching. Maximize the window, then restore it. Check that the picture stays visible without the pairing screen and that center and corner taps still land correctly. Repeat after **Esc** and verify input stays off. Fold during a drag and verify that it ends. Repeat with the phone held both ways.
- In **Zoom tap**, if taps land opposite the intended target, adjust **Orientation** in **Control settings** or press **Ctrl+R** with the mirror focused. Nearside remembers that direction for the current view. The frame dimensions distinguish portrait and landscape but cannot identify a 180° turn. Landscape defaults to **Top right**.
- To test direct touch, enable **Settings → Accessibility → Zoom** on the phone and keep magnification at 1×. Select **Zoom tap** in **Control settings**. Click a Calculator digit near the center. Hover over **Input active** immediately afterward to check for **Touch sequence sent**. iOS does not tell Nearside which screen received the touch or whether it acted on it.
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


