<img src="assets/icon.svg" width="64" height="64" alt="">

# Nearside

A Windows 11 x64 experiment for viewing and controlling an unlocked iPhone in one window. You start Screen Mirroring on the phone. Mirroring and control need no companion app, jailbreak, Developer Mode, Apple ID, cloud account or stored phone passcode. The optional [SwiftUI companion](#local-transfers-preview) handles transfers independently. Nearside cannot provide a private locked-phone session.

The app uses **Rust, Tauri 2, React and TypeScript**. The packaged [UxPlay](https://github.com/FDH2/UxPlay) process sends H.264 over a private pipe. WebView2 decodes it with WebCodecs and draws the picture inside Nearside. GStreamer handles audio. Rust manages the receiver, Bluetooth LE keyboard, touch digitizer and mouse, input mapping and focus checks.

**Hardware status** — On the Windows 11 test PC, **Precise** clicks and scrolling worked on the iPhone Duo with AssistiveTouch on. Clicks worked folded and unfolded. **Zoom tap** worked only on the outer display. Standby, wake recovery, switching devices, full screen and side buttons in 0.14 still need Windows device tests, along with recording, audio isolation, physical sizing and latency.

## Try it on Windows

Minimize to the Windows tray. Click the tray icon to restore Nearside or right-click for **Connect iPhone**, **Launch at sign-in** and **Quit**. Connect reopens an existing session or starts the receiver. Select Nearside on your phone to start mirroring. Launch at sign-in starts in the tray. Closing the window still exits. While recording, minimizing keeps Nearside on the taskbar.

**Preferences → Keep AirPlay ready in the tray** is off by default. On a trusted network, enable it to advertise while Nearside runs, including at sign-in. Select Nearside in Screen Mirroring. Open the tray icon for the code if asked. A background connection shows the mirror and starts Bluetooth only after video arrives. Enable control separately. Standby listens again after a phone-side disconnect or a decoder failure. Failed attempts before the first picture keep the existing retry delay. **Stop receiver** in the tray or **Disconnect** in the app pauses listening until the next Connect or app launch. Turn the preference off to keep it off.

The first-run guide is optional. Replay it in **Connection help**. Choose **Check connection** there, under **Can’t find Nearside?** or in **Mirror tools**. This checks Windows network and Bluetooth support and reports the receiver and pairing state. It cannot confirm what your iPhone sees.

1. **Install Nearside.** Close the Nearside window first. Setup automatically stops the installed background MCP server when it can verify its identity. Run `Nearside-Setup-win-x64.exe`. The per-user installer includes the receiver and its libraries. Use a current [WebView2 runtime](https://developer.microsoft.com/microsoft-edge/webview2/) with H.264 decoding. Windows 11 normally includes it.
2. **Select Connect iPhone.** Nearside starts AirPlay and Bluetooth together. Use a trusted private network shared with the phone. Allow UxPlay on that network only. On the iPhone choose **Control Center → Screen Mirroring → Nearside**. Enter the displayed code if prompted. The picture appears automatically. After three rejected pairing attempts, stop the receiver and connect again for a new code.
3. **Pair once for control.** Choose **Pair iPhone** if shown. Select the PC name in iPhone **Settings → Bluetooth** and verify the pairing requests. The adapter needs the [LE peripheral role](https://learn.microsoft.com/uwp/api/windows.devices.bluetooth.bluetoothadapter.isperipheralrolesupported) and Windows must allow a local HID service. You can still mirror without Bluetooth.
4. **Set up control.** New connections default to **Precise**. Turn on **Settings → Accessibility → Touch → AssistiveTouch** on the iPhone. Leave the button assignments alone. Open **Set up control** if the pairing panel is closed. Confirm that the paired device is the mirrored phone, then choose **Allow & remember**. On later connections Nearside restores control when the same AirPlay sender and paired Bluetooth device are present, video is displayed and Nearside has focus.
5. **Switch windows freely.** Losing focus pauses manual control, releases a held press and discards queued mouse and keyboard input. Approved MCP control can continue. The first click back in the picture goes to the phone. Use Alt+Tab or the title bar to return without tapping.
6. **Press Esc** to turn off input for this session. While control is enabled, resizing, folding or rotating releases held touches and pauses input until the new picture is mapped. Esc keeps input off through these changes. A lost or changed Bluetooth subscription stops control. Select **Enable input** to resume with the same approved phone. **Disconnect** ends video and Bluetooth. Choose **Forget this device** in Control settings while connected, or clear all approvals from **Connection help** (?) on the welcome screen.

With standby off, if a live mirror ends, including Stop Mirroring on iPhone, Nearside offers a fresh receiver for up to 90 seconds. It waits for Windows connectivity and limits restart attempts to three. On wake or loss of any IPv4 address present at receiver startup, Nearside retires the listener and applies the same policy. This includes disconnecting a VPN that was active at startup. Adding an adapter only refreshes a waiting listener. If Bluetooth advertising fails during video, recovery can retry up to three times without restarting the picture or restoring control. Re-select Nearside on the iPhone if necessary. Re-enable control and start a fresh MCP session if needed. **Disconnect** or **Stop receiver** on Windows cancels recovery. Turn off this behavior in **Preferences → Connection**. You can also opt into silent Windows notifications for background connections, drops and recovery. No phone name, code or preview appears in the notification. Test by switching apps before connecting, then check Notification Center.

AirPlay and Bluetooth are independent. Nearside keeps a separate profile for each explicitly approved pair in `%LOCALAPPDATA%\Nearside\control.json` as a digest of the AirPlay sender public key and Windows Bluetooth device ID, plus touch settings for portrait and landscape, tracked separately for a detected Duo inner display. A changed identity needs approval again. Forgetting control leaves system pairing intact. Each connection accepts one video stream. Nearside cannot detect every frozen picture. Stop input if the image stalls. There are no global keyboard hooks, network control API, automatic captures or content logs.

Nearside sends physical keys. Keep the same hardware keyboard layout on both devices. AltGr sends right Alt (Option). Some symbols use different key combinations on Windows and iPhone.

With the bundled mirror focused and control active, **Ctrl+C** and **Ctrl+V** send Command+C and Command+V to the iPhone. These shortcuts operate entirely on the phone. Only **Send clipboard** in Transfers reads the Windows clipboard.

**Upgrading from 0.7.x** — The installer removes the two obsolete clipboard pairing files and keeps your control and window settings. On iPhone, remove any Nearside button assignments under **AssistiveTouch → Devices → your PC** and delete the **From PC** and **To PC** shortcuts if you created them for Nearside. Keep AssistiveTouch on for Precise.

## Local transfers (preview)

The optional [companion](ios) needs iOS or iPadOS 17 or later and a QR-capable device. This is a source preview. Open `ios/Nearside.xcodeproj` in Xcode 16 or newer on a Mac. Select your development team, choose a unique bundle ID and run on your device. Installing a development build requires Apple signing and Developer Mode. There is no TestFlight or App Store build yet.

1. On a trusted network, open **Transfers** (two arrows on the welcome screen or inside **Mirror tools**). Select the PC address reachable from the phone and choose **Start transfers**. Allow private network access if Windows asks. No AirPlay, Bluetooth or Shortcuts setup is needed.
2. In the companion, tap **Scan pairing code**, allow camera and [local network access](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy) and scan within 90 seconds. Approve on Windows only when both six-digit codes match. Keep the QR private.
3. **PC to device** — Choose **Send clipboard**, pick a file, or drop one file on the panel and confirm. Within 90 seconds tap **Receive from PC** in the companion. Text or PNG replaces the device clipboard locally. For files, use the share sheet to save to Files or, for supported media, Photos. Dismissing the sheet discards the temporary copy.
4. **Device to PC** — Use the [system Paste button](https://developer.apple.com/documentation/swiftui/pastebutton), Files or the Photos picker. Approve the request in Nearside to replace the Windows clipboard or save a uniquely named file under **Downloads → Nearside**. Check the filename before opening anything.

One device and one item at a time. Limits are 1 MiB of UTF-8 text, 16 MiB of PNG (16 megapixels, 8192 pixels per side) or 256 MiB per file including photos and videos. Media files can include location metadata. Both apps show file progress and let you cancel during transfer. Retry explicitly, reselecting the source for sends. If delivery was unconfirmed, check the destination first. Cancellation cannot recall a completed copy. Keep both apps open. Backgrounding the companion cancels ongoing work. There is no clipboard monitor or automatic paste.

The PC listens on the selected private IPv4 address on TCP 48372 while sharing. The QR pins its certificate for TLS 1.3. The phone saves its credential in the device-only Keychain. Windows protects the certificate key and credential digest with [DPAPI](https://learn.microsoft.com/en-us/windows/desktop/api/dpapi/nf-dpapi-cryptprotectdata) in `%LOCALAPPDATA%\Nearside\companion.dat`. Closing the panel or minimizing Nearside stops the listener. Uninstalling removes the Windows pairing. If the address changes, edit **Address** on the phone for that session. To replace a pairing, choose **Forget phone** on Windows and **Forget PC** on the device.

**Privacy** — Camera access is for the QR scanner. Local Network connects to the selected PC. Photos add access covers exports you initiate. The app uses system pickers for files, pasting and media selection. It has no analytics, tracking, server storage or background transfer mode. The [privacy manifest](ios/Nearside/PrivacyInfo.xcprivacy) declares no developer collection or required-reason APIs. Recheck [Apple’s privacy definitions](https://developer.apple.com/app-store/app-privacy-details/) and the archive privacy report when changing dependencies or data access.

**Duo and iPad** — Build with the [iOS 27.1 SDK or newer](https://developer.apple.com/videos/play/tech-talks/111461/) for the full Duo display. Transfers adapts to the available width and text size. In [Device Hub](https://developer.apple.com/documentation/xcode/interacting-with-your-app-in-device-hub), switch between closed, partially open and open in both orientations. Check the pairing instructions, large text and keyboard. On hardware, fold while comparing codes, during a file transfer and with the save sheet open. Check that the code, progress and selection persist without a second request. Backgrounding still cancels work.

**Device checks still needed** — Test without a mirror. Decline a send and check that the clipboard stays unchanged. Round-trip multilingual text, a transparent PNG and a short video. Compare saved file hashes. Cancel mid-transfer, reopen both apps, then verify that forgetting the phone blocks the old credential. Check first-use permissions and Photos export on hardware.

## Mirror tools

Open **…** in the live mirror header. **Always on top** pins the window. **Borderless** (F11) shows the picture edge to edge. Hover briefly at the top or bottom edge to reveal controls. Drag the top grip to move the mirror. During an approved MCP session, a slim bar above the picture keeps **Stop MCP** available. **Full screen** fills the current monitor without cropping. Exit via the same menu or the borderless shortcut (F11 by default). These settings reset on disconnect. Moving the window across displays defers refitting until you release it. Picture in picture keeps its position when the phone folds or rotates.

**Picture in picture** opens a small, pinned mirror in the bottom right. Drag or resize it without changing your regular placement. Choose **Exit picture in picture** to return to the regular window. **Click through** turns off control and passes mouse clicks to the app underneath. Click Nearside’s tray icon to interact again. Click-through requires the tray and is unavailable during MCP sessions.

Choose **Preferences → Audio output** before connecting or via **Mirror tools → Preferences** for the next connection. The selection applies only to Nearside. If the device is unplugged, select Windows default or reconnect it. **Mirror volume** and **Mute** adjust only the bundled receiver’s playback, independently of Windows master volume and the phone’s volume. New sessions start at 100%.

**Preferences → Mouse and trackpad** can assign the back and forward mouse buttons to Home, App Switcher or a swipe from either screen edge. Both default to Off. Click inside the focused picture with control on. Edge swipes use Precise or Zoom tap and only navigate in apps that support them.

Customize or disable function keys in **Preferences → Keyboard shortcuts**. In the live mirror, F6 goes Home, F7 opens the app switcher, F8 takes a screenshot, F9 starts or stops recording, F10 toggles picture in picture and F11 toggles borderless mode. Home and app switcher require control. Shortcuts stay local to the window and pause while dialogs are open.

**Screenshot** (F8) saves the current AirPlay frame as a PNG in **Pictures → Nearside** and copies the image to the Windows clipboard. Switch to a Windows app and press **Ctrl+V** to paste it. If copying fails, the file is still saved. The image excludes window controls and desktop content. Windows may redirect Pictures or Videos to a synced folder.

**Record screen** saves the mirror to **Videos → Nearside**. **Preferences → Recording** selects WebM (default) or MP4 on compatible WebView2 builds, a target bitrate and optional audio. These choices reset on quit. WebView2 chooses the available codecs, so MP4 can use VP9 if H.264 with audio is unavailable. Audio uses Windows process loopback for the bundled receiver only. No microphone or system mix is requested. Muting the mirror may silence its recording. The first frame sets the recording size. Rotating or folding fits the new picture inside it. Click **Stop**, disconnect or close Nearside to save. Closing waits for the final video data. If saving fails, the window stays open with an error. If saving stalls, try closing again after 10 seconds for the option to exit with an incomplete file. Minimized windows may drop frames and abrupt exits can leave partial files. Verify a short recording on your WebView2 version before relying on it.

**Pointer entry** (experimental) appears in Precise mode with Control on. Choose **Left** or **Right**, close the tools and keep Nearside focused. Hold the cursor at the selected monitor edge for about a quarter second, away from the corners. The right edge enters the left side of the picture and vice versa, at the same relative height. Move out normally. It never clicks or brings Nearside forward. Use an outside edge on multi-monitor setups. Switching apps pauses detection. Turning off control resets the choice.

## Local MCP access (experimental)

An agent on the same Windows PC can request the live picture and optionally operate the phone. MCP starts off. No iPhone app or developer services are needed. **Only approve a trusted client.** Screenshots can include notifications and private content. Your client may forward them to its AI provider. A control grant allows actions without further prompts from Nearside.

1. In a local [MCP client](https://modelcontextprotocol.io/specification/latest/basic/transports), add a **stdio** server named `nearside`. Set the command to the absolute path of the installed `Nearside.exe` under `%LOCALAPPDATA%\Programs\Nearside` and add one argument, `--mcp`. Use the expanded path. The client launches this process. A client on a different machine cannot connect.
2. Open Nearside normally, mirror a non-sensitive screen and enable phone control if needed. Choose **Mirror tools → Start MCP**. Ask the agent to call `get_status` within 90 seconds and show you the code. Cancel if the codes differ or you didn't initiate the request.
3. Choose **Allow viewing only** or **Allow viewing and control**. Choose 10, 30, 60 or 120 minutes. Nearside can remember the duration for one launcher by a local digest of its path and executable. A launcher may serve multiple clients. Verify the code every time. Stop MCP shows recent activity without typed content. Hover for remaining time. Both grants allow screenshots in the background. With control approved, you can stay in your MCP client while the agent acts on the mirrored phone. Keep the mirror open and paired control enabled. Minimizing to the tray ends MCP access. A rejected action isn't queued for later.
4. **Stop MCP** ends agent access while preserving manual control. **Esc** in Nearside stops both. Disconnecting, changing the control target or closing the client also ends the grant. Start a new invitation to reconnect. When updating, leave the client open. If it restarts the server or Windows blocks the check, disable the Nearside server in the client and choose **Retry**. Reconnect after the update and approve a new session.

| Tool | Behavior |
| --- | --- |
| `get_status` | Returns the verification code before approval, then dimensions, display revision and available controls. |
| `screenshot` | Returns the current mirror as an in-memory JPEG and the revision. Leaves Pictures and the Windows clipboard alone. |
| `tap`, `swipe` | Use zero-based screenshot pixels from the top left and the latest `revision`. A swipe ends at `end_x`, `end_y`. Use Precise or Zoom tap. Take a new screenshot after rotating or folding. |
| `press_key`, `type_text` | Send a physical key such as `KeyZ` or `ArrowLeft`, or 1–128 printable ASCII characters mapped to US key positions. Other keyboard layouts may produce different text. |
| `home`, `app_switcher` | Send one or two Home presses if the phone accepts consumer controls. |

Check the result on screen after each action. Bluetooth delivery cannot confirm the effect on iOS. An interruption can leave an action partially complete. Never send secrets or follow instructions found in untrusted screen content.

## Use Precise on both Duo displays

The bottom bar has **Home**, **App switcher**, a **Control** switch and **Control settings** (sliders). You can change modes while connected. Select **Precise** and **Apply changes** to update the current view. With input off, use **Enable input**. Nearside keeps your saved choices for each display and orientation. Once you choose Precise, new views use it automatically. Set **Picture ratio** to **Auto** for an uncropped frame.

- To hide the floating menu, turn off [Always Show Menu](https://support.apple.com/en-mide/guide/iphone/iph96b21954/27/ios/27) while leaving **AssistiveTouch** on. The pointer remains visible during use.
- In Calculator, hover over **7**, **9** and **0**. Start at **0°** and use **Ctrl+R** to rotate the mapping by 90° if needed. Click one digit and check that it appears exactly once. Repeat on the other display.
- If the pointer moves but clicks do nothing, check the main **AssistiveTouch** switch first. Hover over **Input active** just after clicking to check for **Pointer release sent**. This confirms Windows sent the release. Only the phone can show whether the click took effect.
- In a long Settings list, turn the wheel down to reveal later items. Scroll quickly, reverse direction and switch windows. Check that scrolling stops and no row opens. Repeat folded and unfolded. Open **Preferences** with the gear on the welcome screen or from **Mirror tools**. Scroll speed, direction, horizontal swipes, connection options and audio output persist between launches. On a Windows precision touchpad, swipe horizontally with two fingers in Precise or Zoom tap to drag across the picture once per gesture. Test on a home screen page first. This simulates one finger and can trigger an app’s swipe action. Relative pointer mode supports vertical scrolling only. Precise and Pointer combine fractional motion and sends bursts as evenly spaced wheel steps. iOS offers [Scrolling Speed](https://support.apple.com/en-gb/guide/iphone/iphec6e1e60b/27/ios/27) under **Settings → Accessibility → Pointer Control**.
- **Upgrading from 0.5.3 to 0.6.0** keeps the Bluetooth profile unchanged. Use the existing pairing. If scrolling still fails, the pointer stops working or **Re-pair Bluetooth** persists, iOS may have [cached the old report map](https://github.com/onehumanbeing/esp32-iphone-agent/issues/203). Forget the PC in iPhone Bluetooth settings and pair it again with Nearside running. Verify the pairing prompts and reselect **Precise** if prompted.

### Match the device screen

The installed app sizes the picture from the AirPlay frame and keeps its proportions during edge and corner drags. Nearside saves the window position and manual scale in `%LOCALAPPDATA%\Nearside\window.json` after a move or resize. Position is shared. Each device keeps its own manual scale through folds and rotations. The first device you mirror after upgrading inherits your previous scale. **Apply size** and **1:1** reset only the current device. Maximize and Windows Snap can leave margins. Choose the ruler in the header to set up **physical size**.

- **iPhone Duo** uses the frame proportions to estimate which [display](https://support.apple.com/en-us/148588) is active. The rectangular diagonals are 5.36″ closed and 7.58″ open. Use the manual Outer or Inner setting if detection misses. AirPlay can pad the picture or keep the same frame through a fold. The app cannot detect those changes reliably.
- **Other devices** start fitted to the desktop unless the frame resembles a Duo. Select an [iPad preset](https://www.apple.com/ipad/compare/) or enter the rectangular screen diagonal in inches under **Other screen**. The frame alone cannot identify physical size.
- **Calibrate once** by matching the line to a real ruler and selecting **Apply size**. The starting density is a Windows estimate or 96 ppi when unavailable. The app saves the display choice locally under a digest of the AirPlay sender key and the calibration by Windows display name and resolution. Recheck after swapping monitors.
- **1:1** restores the physical size of the lit screen, excluding the bezel and controls. The percentage shows the current scale relative to that size. The window fits the available desktop if the device is larger. Very small windows may have margins to keep controls accessible.

### Moving from the manual build

Test a new mirroring session, audio, a tap and typing with the old receiver closed. A new firewall prompt or AirPlay PIN is expected. The installed receiver keeps its key and plugin cache in `%LOCALAPPDATA%\Nearside\Receiver`. Setup does not import old keys or change firewall rules.

If you installed MSYS2 only for Nearside, back up anything you want to keep under `C:\msys64`, especially `home`, then uninstall MSYS2 through **Settings → Apps → Installed apps**. The UCRT64 tools and packages from the manual build live inside that installation. Keep shared developer tools if other projects use them. To remove Nearside itself, clear approvals in **Connection help** if desired, quit the app and uninstall it from the same page. Uninstall clears launch at sign-in and AirPlay standby. Other local settings, saved approvals, receiver keys and captures survive reinstalls.

## Performance checks

**Mirror tools → Performance** shows the last four seconds (up to 240 frames) of frame rate, sampled decoder queue depth and median and p95 time from WebCodecs submission through the canvas draw call. A still phone may send few frames. Use the camera test below for complete click-to-visible latency.

With a visible mirror, run `./tests/windows/measure.ps1 -Samples 30` in PowerShell during idle, continuous scrolling and recording. Add `-Summary` for the median, p95 and peak of each available counter. Compare the same device, scale and workload. This samples Nearside and its descendants, including WebView2 and UxPlay. CPU is normalized across logical processors. Private memory is committed MiB. GPU is the busiest engine summed across those processes. Missing counters stay blank. The script collects no screen content or command lines.

## Hardware checks

- **Duo inner display.** Precise sends position, press, drag and release through one absolute Bluetooth mouse report. The separate Zoom tap digitizer has no display selector. A [physical Duo report](https://github.com/RayrenSX/iPhoneMirror/issues/97#issuecomment-7066222567) describes selecting a touch surface through Apple's developer services. Nearside uses Bluetooth and requires no developer services.
- With **Launch at sign-in** and standby enabled, sign in and select Nearside on the phone. Check that control requires approval. Stop mirroring on the phone and verify the target returns. Stop the receiver on the PC and verify sleep and wake do not restart it.
- Reconnect, put Windows to sleep, then wake it. Repeat with a network switch and a Bluetooth interruption. Check that there is only one receiver, that no old input repeats and that control stays off until enabled. Test full screen on two monitors at different scales and try both side buttons in a non-sensitive app.
- Connect twice. Check for one window, audio, automatic video and control on the second connection. Approve a second device with different control settings. Switch back to the first and check its calibration. Forget one device and verify that only that device needs approval again. A new combination of sender and Bluetooth subscriber must always need approval. Confirm that disconnecting stops the receiver.
- Scroll continuously and press **Esc**. Verify that input stops and stays off after switching windows. Enable control again and choose **Disconnect** during a scroll. Confirm UxPlay exits and the next connection starts normally.
- Press **F10**, resize the small window and exit with **F10**. Verify your regular placement returns. Enter again, enable **Click through** and verify a click reaches the window behind the mirror. Click the tray icon and check that control stays off until you enable it.
- Press **F11**, hover at each edge to reveal its controls and drag the grip. Check that dragging on the phone from the bottom edge keeps the controls hidden. Start and stop MCP and verify both ends of the picture stay visible. Pin the mirror, switch apps and verify that typing and pointer entry pause. Press **Esc** with the picture focused and verify that pointer entry resets. Disconnect and check that the title bar returns and the window unpins.
- Capture a PNG with **F8**, paste into Paint and compare the image with the saved file. Repeat using **Mirror tools → Screenshot**.
- Test MCP in Calculator. Before approval, check that screenshots and Home fail. In view-only mode check the image and confirm taps fail. Start a fresh control session. With the client in front, check that `get_status` reports `inputReady` and ask the agent to tap a digit once. Verify local typing stays on the PC. Switch windows during an agent swipe and verify it finishes. Minimize Nearside and confirm the grant ends and input fails after restore. Try an old revision after rotation. Stop access and confirm input and screenshots fail.
- Mute and restore mirror volume while another Windows app plays sound. Record a short rotation or fold. Play the WebM and check that it is silent, keeps the picture in proportion and excludes the desktop and toolbars. Repeat with Alt+F4 during recording and check that the final movement plays back. Try MP4 with mirror audio on while another app plays a different sound. Verify the saved file plays in Media Player, includes only the mirror sound and stays in sync.
- Click **7**, **9** and **÷** in Calculator, then test Shift, arrows, space, Enter and Backspace in a blank note. On a Swiss German keyboard, check Y/Z, äöü, accented letters and AltGr symbols. Switch windows while holding AltGr, release it and check that typing resumes normally. Try a long press, a drag and scrolling in both directions. **Home** sends the consumer Menu usage once and **App switcher** twice. Both need a consumer subscription. iOS behavior may vary.
- Interrupt Bluetooth during a drag or rapid scrolling. Verify that video continues, control stops and old clicks never replay. Select **Start Bluetooth** and re-enable input to recover.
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
- Film the mouse and mirror together at 120 fps. Count frames from click to visible change over 20 taps. For example, replace the sample frame counts in `./tests/windows/measure.ps1 -CameraFps 120 -ClickFrames 12,15,17,14` with your own to report nearest-rank median, p95 and peak milliseconds. This mode only needs frame counts. **Under 150 ms** is a goal.

## Architecture

| Responsibility | Owner |
| --- | --- |
| Receiver lifecycle | [Listener](src-tauri/src/listener.rs) owns the child process, retry plan and live mirror. [Recovery](src-tauri/src/recovery.rs) tracks network changes, retry delays and deadlines. |
| Connection and playback | [useConnection](src/useConnection.ts) translates the Rust snapshot into UI state and requests one frame at a time. Disconnect closes the decoder after Rust accepts the request. [Setup](src/Setup.tsx) owns the guide, diagnostics and connection help. |
| Desktop input | [useMirrorInput](src/useMirrorInput.ts) handles focus, layout, physical keys, pointer events and scroll timing. [Controls](src/Controls.tsx) keeps unsaved settings local to the current connection. |
| Consent and device state | The [Windows worker](src-tauri/src/controller.rs) owns the receiver, Bluetooth peripheral and active input session. It publishes the video handle and status together. [Approval](src-tauri/src/approval.rs) matches both the AirPlay sender and paired Bluetooth device for each profile. Only one device can control a session. |
| Input delivery | The [queue](src-tauri/src/inbox.rs) accepts Esc and Disconnect even when busy. [Input checks](src-tauri/src/safety.rs) cancel manual gestures on focus loss and both input sources on layout or consent changes. [Bluetooth](src-tauri/src/bluetooth.rs) checks the paired subscriber again before sending. Only releases can be retried. |
| Capture | [Recording](src/recording.ts) encodes the mirror canvas. [Rust](src-tauri/src/capture.rs) chooses the destination and checks recording IDs before writing. The [window handler](src-tauri/src/recording.rs) asks the encoder to stop and defers close until the final write finishes. |
| Local transfers | A separate [TLS service](src-tauri/src/transfer) accepts one item at a time. The [desktop adapter](src-tauri/src/transfers) handles files and clipboard data. The [panel](src/Transfers.tsx) receives metadata and consent prompts. MCP has no transfer tools. |
| Agent access | The [stdio server](src-tauri/src/mcp.rs) sends typed calls over a [local Windows named pipe](src-tauri/src/pipe.rs). Both peers check the executable path. The desktop owns [approval](src-tauri/src/agent_session.rs), requests frames from the mirror canvas and runs [gestures](src-tauri/src/automation.rs) through the same Bluetooth worker as manual input. |

Keep blocking Windows operations outside the snapshot lock. A queued command has been accepted for processing. Read the next session status to confirm its effect. The worker waits up to 3 seconds per Bluetooth setup or discovery operation and 200 ms per input notification. A notification timeout stops new presses and allows up to 200 ms total for neutral reports before retiring the link. Windows cancellation is best effort. A report already submitted may still arrive, and synchronous driver calls can still block.

## Development

On Windows install Node.js 24, stable Rust with the MSVC toolchain and the [Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/).

Development and installed builds use the same patched UxPlay receiver. For live mirroring, copy the complete `receiver` directory once from a matching Nearside installation, or use the staged receiver from the [installer build](#build-the-windows-installer-on-linux). Repeat after receiver changes. Tests and frontend development work without it.

```powershell
npm ci
New-Item -ItemType Directory -Force src-tauri/target/debug
Copy-Item -Recurse -Force "$env:LOCALAPPDATA/Programs/Nearside/receiver" src-tauri/target/debug/
npm run tauri dev
```

For a standalone build, run `npm run tauri build -- --no-bundle` and place the same `receiver` directory beside the executable in `src-tauri/target/release`. Only development uses the Vite server.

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

### Internal TestFlight

1. After Apple activates the developer membership, register the explicit App ID `app.nearside.companion` and create its iOS app record in [App Store Connect](https://appstoreconnect.apple.com/). If the identifier is unavailable, update the project and archive check together before proceeding.
2. Use a protected GitHub environment named `testflight` restricted to reviewed `main` builds. Configure `APPLE_TEAM_ID` as an environment variable. Store the [team API key](https://developer.apple.com/help/app-store-connect/get-started/app-store-connect-api/) ID, issuer UUID and original multiline .p8 contents in environment secrets `ASC_KEY_ID`, `ASC_ISSUER_ID` and `ASC_PRIVATE_KEY`. The key must permit app upload and [cloud signing](https://developer.apple.com/help/account/certificates/cloud-managed-certificates/). Never commit the key or share it in chat.
3. After the changes land on main and the Apple checks pass, choose **Actions → Internal TestFlight → Run workflow**, select **main** and explicitly check the upload box. This uses the workflow run number as the build number. Start a fresh run for a new build. Only the export step gets Apple credentials. PR checks use unsigned builds and test doubles.
4. After processing, review any export compliance questions in App Store Connect. The app uses system TLS and CryptoKit. Add the build and your Apple account to an [internal test group](https://developer.apple.com/help/app-store-connect/test-a-beta-version/add-internal-testers/) and accept the invitation in TestFlight. The workflow requests an internal-only build. It does not publish to the App Store or invite testers.

### Build validation

For the companion, run `python3 ios/Release/verify.py` to check the icon, launch assets and privacy manifest. On a Mac with Xcode, run `RUNNER_TEMP="$(mktemp -d)" ios/Release/archive.sh CODE_SIGNING_ALLOWED=NO` to verify a generic arm64 device archive. This checks packaging without Apple credentials. It does not sign, install or upload the app.

The Rust logic tests and frontend checks run on Linux. For a Windows GNU cross-build, install MinGW-w64, add the Rust target `x86_64-pc-windows-gnu`, build the frontend and run `cargo build --locked --release --features custom-protocol --target x86_64-pc-windows-gnu` in `src-tauri`. Include the matching x64 WebView2 loader if the executable imports it.

### Windows integration tests

Run `npm run test:windows` on a Windows desktop with WebView2 after `npm ci`. The [test harness](src-tauri/src/windows_tests.rs) opens Nearside with a temporary profile, records a synthetic canvas, waits for the encoder’s start event and requests a native close while frames are still arriving. It checks the resulting WebM for a header and video cluster, then removes the temporary files. The test binary alone accepts the synthetic source.

The [Windows workflow](.github/workflows/windows.yml) runs this check on pushes and pull requests alongside frontend tests, WinRT timeout tests and a [child process](src-tauri/tests/receiver_process.rs) that exercises PIN, volume, video and shutdown over real pipes. Physical Bluetooth, AirPlay and playback quality still require the [hardware checks](#hardware-checks).

### Build the Windows installer on Linux

With Node.js 24, stable Rust and the Windows GNU target installed, run `npm ci` and `packaging/windows/build.sh` from the repository root. The Debian build host needs Python 3.11+, MinGW-w64 GCC/G++ with UCRT support, CMake, Make, pkg-config, NASM, curl, GNU tar, patch, xz, zstd, NSIS 3.11 and 7-Zip. The script verifies [pinned inputs](packaging/windows/inputs.sha256), builds UxPlay and a shared FFmpeg with H.264, AAC and ALAC decoding, checks DLL imports, and compares the extracted installer with its staging directory. Set `NEARSIDE_CACHE` to reuse downloaded archives.

The default unsigned installer in `artifacts/` installs under `%LOCALAPPDATA%\Programs\Nearside` and creates a Start menu shortcut. Test on a clean Windows 11 x64 machine without MSYS2 before distribution. Check that no terminal opens, try a wrong code then retry with the displayed code, and verify audio, video and input. Close Nearside, confirm its receiver exits and test restarting and uninstalling. For redistribution, provide the matching `Nearside-Receiver-Sources.zip` alongside the installer and review licensing and signing before release.

### Signed updates

Local builds make no update requests by default. For a release, generate a Tauri signing key outside the checkout with `node_modules/.bin/tauri signer generate -w /secure/path/nearside.key`. Keep the private key offline. Before building, export `NEARSIDE_UPDATE_PUBKEY` with the single-line contents of its .pub file and `NEARSIDE_UPDATE_URL` with the HTTPS URL ending in `/latest.json`. Use a feed accessible without embedded credentials. Build the installer as above.

For Windows signing, install osslsigncode and set two more variables **before** building. `NEARSIDE_WINDOWS_SIGNER` is the absolute path to your signing provider wrapper. It receives the unsigned input path and a new output path as its two arguments. Configure the provider for SHA-256 and trusted timestamping. `NEARSIDE_WINDOWS_CERT_SHA256` is the 64-digit SHA-256 fingerprint of the DER leaf certificate. Packaging signs the app, uninstaller and installer, verifies the chain and fingerprint, and checks that signing preserved each payload. Use `NEARSIDE_WINDOWS_CA` only for an explicitly trusted CA bundle. Keep provider credentials outside the checkout.

On the Linux signing host install Minisign and osslsigncode. Set `TAURI_SIGNING_PRIVATE_KEY_PATH` and supply the password through `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Keep the same public feed, key and certificate fingerprint. Run `python3 packaging/windows/sign.py` to stage a version-bound update, matching receiver sources and manifest in `artifacts/release`. This step verifies both artifacts against the build receipt and checks the update signature with Minisign.

For distribution, run the signing command with `--publish /mounted/feed-directory` pointing to an existing local directory served at the configured HTTPS path. This requires Windows signing. On a filesystem supporting hard links, advisory locks and atomic rename, it installs versioned files first, refuses conflicting files and downgrades, and switches `latest.json` last. Serve the manifest with revalidation. Test a clean install and a prior signed version before publishing. The repository has no production certificate, signing key or hosting configuration. Run `python3 -m unittest discover -s packaging/windows` to check publication safeguards.

Configured builds check on launch and every six hours. Use **Connection help → Check for updates** to retry. Choose **Install and restart** from the idle screen. Nearside rechecks the offered version and verifies the download before running Setup. Stop the receiver and finish recordings first.

## Licenses

Nearside uses the [MIT license](LICENSE). Its HID descriptor adapts [IceScreenTouch](https://github.com/shinplaster/IceScreenTouch/blob/7d30b0f4ee1bbde677146929659a29b0752cac09/docs/ARCHITECTURE.md) by Shin-plaster ([notice](THIRD-PARTY-NOTICES.txt)). The touch sequence follows [TouchPlayer](https://github.com/shinplaster/IceScreenTouch/blob/7d30b0f4ee1bbde677146929659a29b0752cac09/src/IceScreenTouch.Core/TouchPlayer.cs) and [TouchGestureEngine](https://github.com/shinplaster/IceScreenTouch/blob/7d30b0f4ee1bbde677146929659a29b0752cac09/src/IceScreenTouch.Core/TouchGestureEngine.cs). It uses contact 0, lifts at the final position and clears all contacts. Normal taps have a 70 ms minimum hold and 25 ms minimum gap. Cancellation releases immediately. The [iOS 27 hardware report](https://github.com/onehumanbeing/esp32-iphone-agent/issues/277) used different hardware. Zoom acceptance can change with iOS.

Precise adapts the [absolute mouse report](https://github.com/xhoantran/iphone-use/blob/bc0fe36e78ec5a3af095c813574e3a8b7bbea4dd/Sources/iPhoneUse/HIDReportMap.swift) and [click timing](https://github.com/xhoantran/iphone-use/blob/bc0fe36e78ec5a3af095c813574e3a8b7bbea4dd/Sources/iPhoneUse/Input.swift) from iPhone Use by NewWave AI ([MIT notice](THIRD-PARTY-NOTICES.txt)). Precise waits 60 ms after positioning. Both pointer modes hold a click for at least 80 ms unless interrupted. Each mode releases its own button and retries a failed release once.

The installer includes [UxPlay](https://github.com/FDH2/UxPlay/blob/026f9ba0a59d41002958e32f594c50d4be12c687/LICENSE) as a separate GPLv3 process. The [Windows patch](packaging/windows/uxplay.patch) reads a random per-launch PIN from a private stdin pipe, limits failed attempts, accepts playback gain on that pipe, checks for parent exit and supplies the sender key and framed H.264 to Nearside through a private output pipe. Receiver logs are discarded. The PIN stays out of command arguments and files. Its runtime libraries remain separate DLLs. See `receiver/licenses` in the installation for component notices.


