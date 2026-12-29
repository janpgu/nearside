# Device testing

Automated tests cannot cover AirPlay, Bluetooth or playback on real devices. Use this checklist before a release, on a Windows 11 PC with an iPhone. Include the Windows build, Bluetooth adapter and driver, iPhone model and iOS version when you report a problem.

## Connection

- [ ] Connect twice. The second connection restores audio, video and control in the same window.
- [ ] Disconnect. The receiver exits.
- [ ] Turn on **Launch at sign-in** and standby, then sign in and connect from the phone. Control stays off until approved.
- [ ] Stop mirroring on the phone. Nearside becomes available again.
- [ ] Put Windows to sleep and wake it, switch networks, and interrupt Bluetooth. Only one receiver runs, no old input repeats and control stays off until enabled.
- [ ] Stop the receiver, then sleep and wake. It stays stopped.
- [ ] Approve a second device with other settings. Each device keeps its own settings, and forgetting one leaves the other approved.

## Input

### Precise

- [ ] In Calculator, each click enters exactly one digit, including near the edges.
- [ ] If the phone pointer reaches the edge at one third of the mirror, enable **Correct 3× pointer travel**. Check hover, clicks, drags and scrolling at the center and edges. Reconnect and verify the setting is specific to the display and orientation. Turn it off to restore the normal range.
- [ ] Long press, drag and scroll in both directions.
- [ ] Scroll a long list quickly, reverse, and switch windows. Scrolling stops and no row opens.
- [ ] Mouse side buttons perform their assigned actions.

### Drags

- [ ] Draw in [Markup](https://support.apple.com/guide/iphone/draw-and-handwrite-with-markup-iph893c6f8bf/27/ios/27), slowly and quickly in all three modes. The line follows the mouse and ends where you release.
- [ ] In Pointer mode, drag quickly across a wide window and release. A small mouse movement afterwards causes no jump.
- [ ] Flick a long list and release while moving. Scrolling continues smoothly.
- [ ] Drag for 10 seconds without pausing. Control stays on.
- [ ] Switch windows during a drag. The drag ends, and typing stays on the PC.
- [ ] Press **Esc**, disconnect or lose Bluetooth during a drag. Input stops and does not resume by itself.

### Zoom tap and Pointer

- [ ] **Zoom tap:** Turn on **Settings → Accessibility → Zoom** at 1×. Tap a Calculator digit. If nothing happens, hover over **Input active** and look for **Touch sequence sent**.
- [ ] **Zoom tap:** Draw across the center in Markup, before and after rotating.
- [ ] **Pointer:** Move slowly, then flick across the picture. The iPhone pointer covers a similar distance.

### Keyboard

- [ ] Shift, arrows, space, Enter and Backspace.
- [ ] AltGr symbols and accented letters on a non-US layout.
- [ ] Switch windows while holding AltGr. Typing works normally afterward.
- [ ] **Home** and **App switcher**.
- [ ] Enable Windows paste and test a URL with punctuation in Notes. Ctrl+Shift+V still pastes the phone clipboard. Multiline or unsupported text types nothing.
- [ ] With **Automatic (Windows)** selected, switch layouts with Win+Space while Nearside has focus. Match the phone’s hardware layout and test Italian `città`, German `Yz` and an AltGr symbol. Check for differences between AltGr and Option.
- [ ] Pin a paste layout, switch Windows layouts and restart Nearside. The pinned layout still applies. Removing it from Windows blocks paste until you choose another layout.
- [ ] Press Esc or switch windows during a long paste. No further characters appear after refocusing.

## Display

- [ ] Actual size matches the device at 100% and 150% display scaling.
- [ ] Position and scale return after restarting, also with a monitor disconnected.
- [ ] Rotate, fold and unfold, also during a drag. Clicks still land correctly.
- [ ] Maximize, restore and full screen on monitors with different scaling.
- [ ] Picture in picture returns to the previous window. **Click through** passes clicks to the window behind.
- [ ] Borderless shows its controls at the top and bottom edges only.

## Capture

- [ ] **F8** saves a screenshot and copies it to the clipboard.
- [ ] Record while rotating the phone. The video keeps its proportions and excludes the desktop.
- [ ] Record with audio while another app plays sound. The file contains only the phone's audio and stays in sync.
- [ ] Close Nearside while recording. The last seconds are saved.
- [ ] Interrupt a recording while disconnecting. If a partial video is saved, its filename stays visible alongside any connection error. Dismissing the warning leaves the connection error visible.
- [ ] Freeze the WebView for a second while recording with audio. The recording continues and stays in sync afterward.
- [ ] Mirror volume and mute leave other apps unchanged.

## MCP

- [ ] Before approval, screenshots and input are refused.
- [ ] **Viewing only** allows screenshots and refuses taps.
- [ ] With control approved, a tap registers once and local typing stays on the PC.
- [ ] Ask the assistant to type 100 characters while you move the mouse over the mirror. The text is complete and the session stays active.
- [ ] A tap with an outdated revision is refused after rotating.
- [ ] Stopping MCP or minimizing to the tray ends access.

## Transfers

- [ ] Pair, decline a request, then send text, a PNG and a video in both directions. File hashes match.
- [ ] Send a file with an emoji in its name, and one close to 256 MiB.
- [ ] In both directions, edit or replace the original while waiting for approval. The received file matches the version offered. Include a file from iCloud or another provider.
- [ ] Cancel during a transfer. No partial file remains.
- [ ] With Shared clipboard off, both shortcuts fail. Enable it and transfer Unicode text and an image each way with the panel closed, including from the tray after restarting Nearside.
- [ ] Lock Windows or switch to a Public network. Neither shortcut can read or replace the PC clipboard. Return to the Private network and unlock to resume.
- [ ] With sharing enabled, a file still requires approval. Turn sharing off and verify shortcuts stop working after restart.
- [ ] Forget the phone. The old pairing stops working for both manual transfers and shortcuts.
- [ ] The properties of a received file show that it came from another computer. On an exFAT drive, the panel says that the mark is missing.
- [ ] On a foldable iPhone, fold and unfold while comparing codes, during a transfer and with the share sheet open. Nothing restarts.

## Latency

Film the mouse and the mirror together at 120 fps and count the frames from click to visible change over 20 taps. Aim for less than 150 ms.

```powershell
./tests/windows/measure.ps1 -CameraFps 120 -ClickFrames 12,15,17,14
```

The script reports the median, 95th percentile and peak in milliseconds.
