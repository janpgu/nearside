# Hardware tests

Automated tests do not cover physical Bluetooth, AirPlay or playback quality. Use these manual checks on a Windows 11 x64 PC with real devices.

**Status:** On the Windows 11 test PC, **Precise** clicks and scrolling worked on the iPhone Duo with AssistiveTouch on, folded and unfolded. **Zoom tap** worked only on the outer display. Standby, wake recovery, switching devices, full screen and side buttons in 0.14 still need Windows device tests, along with recording, audio isolation, physical sizing and latency. The [Unreleased](../CHANGELOG.md#unreleased) changes have not been tested on hardware.

When reporting results, include the Windows build, adapter and driver, iPhone model, iOS version and receiver version.

## Connections

### Standby and recovery

- With **Launch at sign-in** and standby enabled, sign in and select Nearside on the phone. Check that control requires approval.
- Stop mirroring on the phone and verify the target returns.
- Stop the receiver on the PC and verify sleep and wake do not restart it.
- Reconnect, put Windows to sleep, then wake it. Repeat with a network switch and a Bluetooth interruption. Check that there is only one receiver, that no old input repeats and that control stays off until enabled.
- Turn on notifications, switch apps before connecting, then check Notification Center.

### Reconnecting and switching devices

- Connect twice. Check for one window, audio, automatic video and control on the second connection.
- Approve a second device with different control settings. Switch back to the first and check its calibration.
- Forget one device and verify that only that device needs approval again. A new combination of sender and Bluetooth subscriber must always need approval.
- Confirm that disconnecting stops the receiver.

### Interruptions during input

- Scroll continuously and press **Esc**. Verify that input stops and stays off after switching windows.
- Enable control again and choose **Disconnect** during a scroll. Confirm UxPlay exits and the next connection starts normally.
- Interrupt Bluetooth during a drag or rapid scrolling. Verify that video continues, control stops and old clicks never replay. Select **Start Bluetooth** and re-enable input to recover.

## Input

### Precise

Precise sends position, press, drag and release through one absolute Bluetooth mouse report.

- In Calculator, hover over **7**, **9** and **0**, click one digit and check that it appears exactly once. Repeat on both Duo displays.
- Click **7**, **9** and **÷** in Calculator.
- Try a long press, a drag and scrolling in both directions.
- In a long Settings list, turn the wheel down to reveal later items. Scroll quickly, reverse direction and switch windows. Check that scrolling stops and no row opens. Repeat folded and unfolded.
- Try both side buttons in a non-sensitive app.

### Drags

- Move an icon on the home screen or draw in [Markup](https://support.apple.com/guide/iphone/draw-and-handwrite-with-markup-iph893c6f8bf/27/ios/27), slowly and quickly. Check that the drag follows the mouse, ends where you release and never sticks.
- Drag for at least 10 seconds without pausing. Check that control stays on.
- Alt+Tab out during a drag, type into a PC app, then click a digit in the mirror. Verify the drag ends, typing stays local and the digit registers exactly once.
- Repeat after Esc, Bluetooth loss, a second subscriber or ending mirroring. Verify that focus alone cannot restart a disabled session.

### Zoom tap and pointer

The Zoom tap digitizer has no display selector. A [physical Duo report](https://github.com/RayrenSX/iPhoneMirror/issues/97#issuecomment-7066222567) describes selecting a touch surface through Apple's developer services. Nearside uses Bluetooth and requires no developer services.

- **Direct touch:** Enable **Settings → Accessibility → Zoom** on the phone and keep magnification at 1×. Select **Zoom tap** in **Control settings**. Click a Calculator digit near the center. Hover over **Input active** immediately afterward to check for **Touch sequence sent**. iOS does not tell Nearside which screen received the touch or whether it acted on it.
- **Missed or misplaced taps:** Use a blank note with Markup. Confirm a finger can draw, then drag across the center of the mirror on each display. Check for a stroke anywhere, including after rotating. No screen data or coordinates are logged.
- **Pointer mode:** Turn on AssistiveTouch and select **Pointer**. Move slowly, then flick the mouse quickly across the whole picture. Check that the iPhone pointer covers a similar distance and keeps its direction. Drag quickly and check that the release still arrives.

### Keyboard

- Test Shift, arrows, space, Enter and Backspace in a blank note.
- On a Swiss German keyboard, check Y/Z, äöü, accented letters and AltGr symbols.
- Switch windows while holding AltGr, release it and check that typing resumes normally.
- **Home** sends the consumer Menu usage once and **App switcher** twice. Both need a consumer subscription. iOS behavior may vary.

## Display

### Size and placement

- Check the size against the device at 100% and 150% Windows display scaling. Try folding, unfolding, rotating and moving to another monitor.
- Resize and move Nearside, then close, reopen and reconnect. Verify the position and scale return. Try disconnecting the second monitor before relaunching.
- Maximize the window, then restore it. Check that the picture stays visible without the pairing screen and that center and corner taps still land correctly. Repeat after **Esc** and verify input stays off.
- Fold during a drag and verify that it ends. Repeat with the phone held both ways.

### Window modes

- **Full screen:** Test on two monitors at different scales.
- **Picture in picture:** Press **F10**, resize the small window and exit with **F10**. Verify your regular placement returns. Enter again, enable **Click through** and verify a click reaches the window behind the mirror. Click the tray icon and check that control stays off until you enable it.
- **Borderless:** Press **F11**, hover at each edge to reveal its controls and drag the grip. Check that dragging on the phone from the bottom edge keeps the controls hidden. Start and stop MCP and verify both ends of the picture stay visible.
- **Pin and pointer entry:** Pin the mirror, switch apps and verify that typing and pointer entry pause. Press **Esc** with the picture focused and verify that pointer entry resets.
- Disconnect and check that the title bar returns and the window unpins.

## Capture

### Screenshots

Capture a PNG with **F8**, paste into Paint and compare the image with the saved file. Repeat using **Mirror tools → Screenshot**.

### Recordings

- Mute and restore mirror volume while another Windows app plays sound.
- Record a short rotation or fold without audio. Play the WebM and check that it is silent, keeps the picture in proportion and excludes the desktop and toolbars.
- Repeat with Alt+F4 during recording and check that the final movement plays back.
- Try MP4 with mirror audio on while another app plays a different sound. Verify the saved file plays in Media Player, includes only the mirror sound and stays in sync.
- **Brief freeze:** Record with audio while the phone plays a video with clear, regular sounds, such as a metronome. Make Nearside freeze for about a second, for example by suspending and resuming its WebView2 renderer process. Record for at least 30 seconds more. Check that the recording continues, the freeze leaves silence in the audio, and sound and picture still match afterward and at the end.

## MCP

Use Calculator and a non-sensitive screen.

- **Before approval:** Check that screenshots and Home fail.
- **View only:** Check the image and confirm taps fail.
- **Control:** Start a fresh control session. With the client in front, check that `get_status` reports `inputReady` and ask the agent to tap a digit once. Verify local typing stays on the PC.
- **Focus:** Switch windows during an agent swipe and verify it finishes.
- **Hovering:** In a blank note, ask the agent to type about 100 characters. Keep moving the mouse over the focused mirror meanwhile. Verify that the text arrives completely and that control and the MCP session stay on. Repeat during an agent swipe.
- **Tray:** Minimize Nearside and confirm the grant ends and input fails after restore.
- **Old revision:** Try an old revision after rotation.
- **Stop:** Stop access and confirm input and screenshots fail.

With [Pointer entry](user-guide.md#pointer-entry-experimental) on, a click during a long agent action can still end control. This is a known limitation.

## Local transfers

Test without a mirror. These checks are still needed on hardware.

- Decline a send and check that the clipboard stays unchanged.
- Round-trip multilingual text, a transparent PNG and a short video. Compare saved file hashes.
- Cancel mid-transfer, reopen both apps, then verify that forgetting the phone blocks the old credential.
- Check first-use permissions and Photos export.
- Send a file with an emoji in its name in both directions.
- Transfer a file close to 256 MiB over slow Wi-Fi.
- Open a file received on Windows and check that its properties show it came from another computer. Repeat with Downloads on an exFAT drive and check the note in the panel.

### Duo and iPad

Build with the [iOS 27.1 SDK or newer](https://developer.apple.com/videos/play/tech-talks/111461/) for the full Duo display. Transfers uses [active division regions](https://developer.apple.com/videos/play/tech-talks/111463/) to separate the incoming item and send controls around the fold. Flat windows adapt to available width and text size.

- In [Device Hub](https://developer.apple.com/documentation/xcode/interacting-with-your-app-in-device-hub), switch between closed, partially open and open in both orientations. Check the pairing instructions, large text and keyboard.
- On hardware, fold while comparing codes, during a file transfer and with the save sheet open. Check that the code, progress and selection persist without a second request. Backgrounding still cancels work.

## Latency

Film the mouse and mirror together at 120 fps. Count frames from click to visible change over 20 taps. Replace the sample frame counts with your own to report nearest-rank median, p95 and peak milliseconds:

```powershell
./tests/windows/measure.ps1 -CameraFps 120 -ClickFrames 12,15,17,14
```

This mode only needs frame counts. **Under 150 ms** is a goal.

For resource use, see [Performance measurements](development.md#performance-measurements).
