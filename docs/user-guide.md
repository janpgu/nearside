# User guide

- [Set up mirroring and control](#set-up-mirroring-and-control)
- [Connections](#connections)
- [Control](#control)
- [Display size](#display-size)
- [Mirror tools](#mirror-tools)
- [Preferences](#preferences)
- [Local transfers (preview)](#local-transfers-preview)
- [Troubleshooting](#troubleshooting)
- [Data on your PC](#data-on-your-pc)
- [Upgrade or remove Nearside](#upgrade-or-remove-nearside)

For agents on the same PC, see [Local MCP access](mcp.md).

## Set up mirroring and control

The first-run guide is optional. Replay it in **Connection help**.

1. **Install Nearside.** Close the Nearside window first. Run `Nearside-Setup-win-x64.exe`. The per-user installer includes the receiver and its libraries. Use a current [WebView2 runtime](https://developer.microsoft.com/microsoft-edge/webview2/) with H.264 decoding. Windows 11 normally includes it.
2. **Select Connect iPhone.** Nearside starts AirPlay and Bluetooth together. Use a trusted private network shared with the phone and allow UxPlay on that network only. On the iPhone, choose **Control Center → Screen Mirroring → Nearside**. Enter the displayed code if prompted. The picture appears automatically. After three rejected pairing attempts, stop the receiver and connect again for a new code.
3. **Pair once for control.** Choose **Pair iPhone** if shown. Select the PC name in iPhone **Settings → Bluetooth** and verify the pairing requests. The adapter needs the [LE peripheral role](https://learn.microsoft.com/uwp/api/windows.devices.bluetooth.bluetoothadapter.isperipheralrolesupported) and Windows must allow a local HID service. You can still mirror without Bluetooth.
4. **Set up control.** New connections default to **Precise**. Turn on **Settings → Accessibility → Touch → AssistiveTouch** on the iPhone. Leave the button assignments alone. Open **Set up control** if the pairing panel is closed. Confirm that the paired device is the mirrored phone, then choose **Allow & remember**.

On later connections Nearside restores control when the same AirPlay sender and paired Bluetooth device are present, video is displayed and Nearside has focus.

## Connections

AirPlay and Bluetooth are independent. Each connection accepts one video stream. **Disconnect** ends video and Bluetooth.

Nearside cannot detect every frozen picture. Stop input if the image stalls.

### Tray

- Minimize to send Nearside to the Windows tray. While recording, minimizing keeps it on the taskbar.
- Click the tray icon to restore Nearside or right-click for **Connect iPhone**, **Launch at sign-in** and **Quit**.
- **Connect iPhone** reopens an existing session or starts the receiver. Select Nearside on your phone to start mirroring.
- **Launch at sign-in** starts Nearside in the tray.
- Closing the window still exits.

### AirPlay standby

**Preferences → Keep AirPlay ready in the tray** is off by default. Enable it on a trusted network to advertise while Nearside runs, including at sign-in.

- Select Nearside in Screen Mirroring. Open the tray icon for the code if asked.
- A background connection shows the mirror and starts Bluetooth only after video arrives. Enable control separately.
- Standby listens again after a phone-side disconnect or a decoder failure. Failed attempts before the first picture keep the existing retry delay.
- **Stop receiver** in the tray or **Disconnect** in the app pauses listening until the next Connect or app launch. Turn the preference off to keep it off.

### Automatic recovery

With standby off, Nearside offers a fresh receiver for up to 90 seconds if a live mirror ends, including through Stop Mirroring on the iPhone. It waits for Windows connectivity and limits restart attempts to three.

- **Wake and network changes:** On wake, or on loss of any IPv4 address present at receiver startup, Nearside retires the listener and applies the same policy. This includes disconnecting a VPN that was active at startup. Adding an adapter only refreshes a waiting listener.
- **Bluetooth:** If Bluetooth advertising fails during video, recovery can retry up to three times without restarting the picture or restoring control.
- **Afterward:** Re-select Nearside on the iPhone if necessary. Re-enable control and start a fresh MCP session if needed.
- **To cancel:** Choose **Disconnect** or **Stop receiver** on Windows. Turn off recovery in **Preferences → Connection**.

### Notifications

You can opt into silent Windows notifications for background connections, drops and recovery. No phone name, code or preview appears in them. To test, switch apps before connecting, then check Notification Center.

## Control

The bottom bar has **Home**, **App switcher**, a **Control** switch and **Control settings** (sliders). Nearside keeps a separate profile for each approved pair of phone and Bluetooth device. A changed identity needs approval again.

### Pause and stop input

- **Switch windows freely.** Losing focus pauses manual control, releases a held press and discards queued mouse and keyboard input. Approved MCP control can continue. The first click back in the picture goes to the phone. Use Alt+Tab or the title bar to return without tapping.
- **Press Esc** to turn off input for this session. Esc keeps input off through resizing, folding and rotating. Select **Enable input** to resume with the same approved phone.
- **Resizing, folding or rotating** while control is enabled releases held touches and pauses input until the new picture is mapped.
- **A lost or changed Bluetooth subscription** stops control.
- **To forget a device,** choose **Forget this device** in Control settings while connected, or clear all approvals from **Connection help** (?) on the welcome screen. Forgetting control leaves system pairing intact.

If Bluetooth is slower than the mouse, a drag skips intermediate positions but still ends at the right place. If more clicks, keys or wheel steps are waiting than Nearside can hold, it stops control instead of dropping one of them.

### Choose a mode

You can change modes while connected. Select a mode and **Apply changes** to update the current view. With input off, use **Enable input**. Nearside keeps your saved choices for each display and orientation. Once you choose Precise, new views use it automatically.

| Mode                  | iPhone setting                                              | Notes                                                                      |
| --------------------- | ----------------------------------------------------------- | -------------------------------------------------------------------------- |
| **Precise** (default) | **AssistiveTouch** on                                       | Absolute position, press, drag and scrolling. Worked on both Duo displays. |
| **Zoom tap**          | **Settings → Accessibility → Zoom** on, magnification at 1× | Direct touch. Worked only on the outer Duo display.                        |
| **Pointer**           | [AssistiveTouch](https://support.apple.com/en-us/111775) on | Relative mouse fallback. Vertical scrolling only.                          |

**Precise**

- To hide the floating menu, turn off [Always Show Menu](https://support.apple.com/en-mide/guide/iphone/iph96b21954/27/ios/27) while leaving **AssistiveTouch** on. The pointer remains visible during use.
- In Calculator, hover over **7**, **9** and **0**. Start at **0°** and use **Ctrl+R** to rotate the mapping by 90° if needed. Click one digit and check that it appears exactly once. Repeat on the other display.

**Zoom tap**

- If taps land opposite the intended target, adjust **Orientation** in **Control settings** or press **Ctrl+R** with the mirror focused. Nearside remembers that direction for the current view.
- The frame dimensions distinguish portrait and landscape but cannot identify a 180° turn. Landscape defaults to **Top right**.

**Pointer**

- Move within the picture and click where the **iPhone pointer** lands. Relative movement and acceleration can separate the two cursors.
- Nearside splits fast motion into several reports so that it does not fall short.

### Picture ratio

**Auto** maps the entire decoded frame, for an uncropped picture. The selector only adjusts input mapping. Nearside's own margins always ignore clicks.

If the video includes black bars, open **Control settings** and choose the phone's portrait ratio to exclude them. Use **11 × 16** for a wider display, **9 × 19.5** for a tall display or **9 × 16** for a classic widescreen display. The presets assume a centered, uncropped picture.

### Keyboard

Nearside sends physical keys. Keep the same hardware keyboard layout on both devices. AltGr sends right Alt (Option). Some symbols use different key combinations on Windows and iPhone.

With the mirror focused and control active, **Ctrl+C** and **Ctrl+V** send Command+C and Command+V to the iPhone. These shortcuts operate entirely on the phone. Only **Send clipboard** in Transfers reads the Windows clipboard.

### Scrolling and gestures

- Precise and Pointer combine fractional motion and send bursts as evenly spaced wheel steps. iOS offers [Scrolling Speed](https://support.apple.com/en-gb/guide/iphone/iphec6e1e60b/27/ios/27) under **Settings → Accessibility → Pointer Control**.
- On a Windows precision touchpad, swipe horizontally with two fingers in Precise or Zoom tap to drag across the picture once per gesture. Test on a home screen page first. This simulates one finger and can trigger an app's swipe action.
- **Preferences → Mouse and trackpad** can assign the back and forward mouse buttons to Home, App Switcher or a swipe from either screen edge. Both default to Off. Click inside the focused picture with control on. Edge swipes use Precise or Zoom tap and only navigate in apps that support them.

### Pointer entry (experimental)

Pointer entry moves the iPhone pointer when your cursor reaches the edge of the monitor. It appears in Precise mode with Control on.

1. Choose **Left** or **Right**, close the tools and keep Nearside focused.
2. Hold the cursor at the selected monitor edge for about a quarter second, away from the corners. The right edge enters the left side of the picture and vice versa, at the same relative height.
3. Move out normally.

It never clicks or brings Nearside forward. Use an outside edge on multi-monitor setups. Switching apps pauses detection. Turning off control resets the choice.

**Known limitation:** While Pointer entry is on, a click during a long agent action can end control and the MCP session.

## Display size

The installed app sizes the picture from the AirPlay frame and keeps its proportions during edge and corner drags. Nearside saves the window position and manual scale after a move or resize. Position is shared. Each device keeps its own manual scale through folds and rotations. **Apply size** and **1:1** reset only the current device. Maximize and Windows Snap can leave margins.

Choose the ruler in the header to set up **physical size**.

- **iPhone Duo** uses the frame proportions to estimate which [display](https://support.apple.com/en-us/148588) is active. The rectangular diagonals are 5.36″ closed and 7.58″ open. Use the manual Outer or Inner setting if detection misses. AirPlay can pad the picture or keep the same frame through a fold. The app cannot detect those changes reliably.
- **Other devices** start fitted to the desktop unless the frame resembles a Duo. Select an [iPad preset](https://www.apple.com/ipad/compare/) or enter the rectangular screen diagonal in inches under **Other screen**. The frame alone cannot identify physical size.
- **Calibrate once** by matching the line to a real ruler and selecting **Apply size**. The starting density is a Windows estimate, or 96 ppi when unavailable. Recheck after swapping monitors.
- **1:1** restores the physical size of the lit screen, excluding the bezel and controls. The percentage shows the current scale relative to that size. The window fits the available desktop if the device is larger. Very small windows may have margins to keep controls accessible.

## Mirror tools

Open **…** in the live mirror header.

### Window modes

These settings reset on disconnect.

- **Always on top** pins the window.
- **Borderless** (F11) shows the picture edge to edge. Hover briefly at the top or bottom edge to reveal controls. Drag the top grip to move the mirror. During an approved MCP session, a slim bar above the picture keeps **Stop MCP** available.
- **Full screen** fills the current monitor without cropping. Exit via the same menu or the borderless shortcut (F11 by default).
- **Picture in picture** (F10) opens a small, pinned mirror in the bottom right. Drag or resize it without changing your regular placement. It keeps its position when the phone folds or rotates. Choose **Exit picture in picture** to return to the regular window.
- **Click through** turns off control and passes mouse clicks to the app underneath. Click Nearside's tray icon to interact again. It requires the tray and is unavailable during MCP sessions.

Moving the window across displays defers refitting until you release it.

### Screenshots

**Screenshot** (F8) saves the current AirPlay frame as a PNG in **Pictures → Nearside** and copies the image to the Windows clipboard. Switch to a Windows app and press **Ctrl+V** to paste it. If copying fails, the file is still saved. The image excludes window controls and desktop content.

Windows may redirect Pictures or Videos to a synced folder.

### Recording

**Record screen** (F9) saves the mirror to **Videos → Nearside**. Click **Stop**, disconnect or close Nearside to save. Closing waits for the final video data. Verify a short recording on your WebView2 version before relying on it.

- **Format:** **Preferences → Recording** selects WebM (default) or MP4 on compatible WebView2 builds, a target bitrate and optional audio. These choices reset on quit. WebView2 chooses the available codecs, so MP4 can use VP9 if H.264 with audio is unavailable.
- **Picture:** The first frame sets the recording size. Rotating or folding fits the new picture inside it. Minimized windows may drop frames.
- **Audio:** Nearside captures the bundled receiver only, through Windows process loopback. It requests no microphone or system mix. Muting the mirror may silence its recording.
- **Short stalls:** If Nearside freezes briefly, the recording continues. Audio from the stall is lost and leaves silence, so later sound still matches the picture. You may hear a click. A recording with audio stops if audio cannot be processed for several seconds.
- **Failures:** If a recording fails, the message gives the reason and names the partial file in **Videos → Nearside**, if one was saved.
- **Closing problems:** If saving fails, the window stays open with an error. If saving stalls, try closing again after 10 seconds for the option to exit with an incomplete file. Abrupt exits can leave partial files.

### Performance

**Mirror tools → Performance** shows the last four seconds (up to 240 frames) of frame rate, sampled decoder queue depth, and median and p95 time from WebCodecs submission through the canvas draw call. A still phone may send few frames. For complete click-to-visible latency, use the [camera test](hardware-tests.md#latency).

## Preferences

Open **Preferences** with the gear on the welcome screen or from **Mirror tools**. Scroll speed, direction, horizontal swipes, connection options and audio output persist between launches.

### Audio output

Choose **Preferences → Audio output** before connecting, or via **Mirror tools → Preferences** for the next connection. The selection applies only to Nearside. If the device is unplugged, select Windows default or reconnect it.

**Mirror volume** and **Mute** adjust only the bundled receiver's playback, independently of Windows master volume and the phone's volume. New sessions start at 100%.

### Keyboard shortcuts

Customize or disable function keys in **Preferences → Keyboard shortcuts**. Shortcuts stay local to the window and pause while dialogs are open.

| Default key | Action in the live mirror       |
| ----------- | ------------------------------- |
| F6          | Home (requires control)         |
| F7          | App switcher (requires control) |
| F8          | Take a screenshot               |
| F9          | Start or stop recording         |
| F10         | Toggle picture in picture       |
| F11         | Toggle borderless mode          |

### Updates

Builds with a configured update feed check on launch and every six hours. Use **Connection help → Check for updates** to retry. Stop the receiver and finish recordings first, then choose **Install and restart** from the idle screen. Nearside rechecks the offered version and verifies the download before running Setup. Local builds make no update requests by default.

## Local transfers (preview)

The optional [companion](../ios) needs iOS or iPadOS 17 or later and a QR-capable device. Internal testers can install it via TestFlight. There is no public App Store build yet. To build it from source, see [Development](development.md#build-the-companion). No AirPlay, Bluetooth or Shortcuts setup is needed.

### Pair

1. On a trusted network, open **Transfers** (two arrows on the welcome screen or inside **Mirror tools**) and choose **Start transfers**. Nearside suggests the active network and remembers the last address verified by your device. If needed, use **Connection** to choose your Wi-Fi or Ethernet address. Allow private network access if Windows asks.
2. In the companion, tap **Scan pairing code**, allow camera and [local network access](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy) and scan within 90 seconds. Keep the QR code private.
3. Approve on Windows only when both six-digit codes match.

To replace a pairing, choose **Connection → Forget phone** on Windows before starting sharing and **Paired PC settings → Forget PC** on the device. If the PC's address changes, edit it in **Paired PC settings** on the phone for that session.

### PC to device

1. Choose **Send clipboard** or **Choose a file** to start sharing. During a session you can also drop one file on the panel and confirm.
2. With the companion open, the item type, size and any filename appear automatically. Tap **Copy to clipboard** or **Save or share** within 90 seconds.

- Text or PNG replaces the device clipboard locally.
- For files, use the share sheet to save to Files or, for supported media, Photos. Dismissing the sheet discards the temporary copy.
- If the companion can't accept an item, it says so and keeps watching. Cancel the offer on Windows or send another item.
- Older companions use **Receive from PC**. With an older Windows build, use **Receive manually**.

### Device to PC

1. On Windows, choose **Receive from device** if sharing is stopped.
2. On your device, use the [system Paste button](https://developer.apple.com/documentation/swiftui/pastebutton), Files or the Photos picker.
3. Approve the request in Nearside to replace the Windows clipboard or save a uniquely named file under **Downloads → Nearside**.

Check the filename before opening anything. Nearside marks received files as downloaded from the internet, so Windows can warn before opening them. Some drives, such as FAT and exFAT, cannot store the mark. The file is still saved there, and the panel tells you.

### Transfer limits

| Kind                              | Limit                                       |
| --------------------------------- | ------------------------------------------- |
| Text                              | 1 MiB of UTF-8                              |
| PNG                               | 16 MiB, 16 megapixels, 8192 pixels per side |
| File, including photos and videos | 256 MiB                                     |

- One device and one item at a time. Keep both apps open. Backgrounding the companion cancels ongoing work.
- Both apps show file progress and let you cancel during transfer. Cancellation cannot recall a completed copy.
- A transfer stops after 30 seconds without progress. The [time limits](transfer-protocol.md#time-limits) for large files need both apps up to date. With an older app, a transfer ends after 300 seconds.
- Nothing retries by itself. Retry explicitly, reselecting the source for sends. If delivery was unconfirmed, check the destination first.
- Filenames can contain emoji and other languages. Names with reserved, control or hidden characters are rejected. See the [filename rules](transfer-protocol.md#filenames).
- Media files can include location metadata.
- There is no clipboard monitor or automatic paste.
- If the panel says that Windows stopped accepting connections, check your network and start Transfers again.

### Transfer security and privacy

- While sharing, the PC listens on the selected private IPv4 address on TCP 48372. Closing the panel or minimizing Nearside stops the listener.
- The QR code pins the PC's certificate for TLS 1.3. The phone saves its credential in the device-only Keychain. Windows protects the certificate key and credential digest with [DPAPI](https://learn.microsoft.com/en-us/windows/desktop/api/dpapi/nf-dpapi-cryptprotectdata).
- While the paired companion is in the foreground, it checks the selected PC for pending items over pinned TLS. This only requests metadata for an item you chose to share. Receiving its contents requires a tap.
- Camera access is for the QR scanner. Photos add access covers exports you initiate. The app uses system pickers for files, pasting and media selection.
- The companion has no analytics, tracking, server storage or background transfer mode. Its [privacy manifest](../ios/Nearside/PrivacyInfo.xcprivacy) declares no developer collection or required-reason APIs.

The [transfer protocol](transfer-protocol.md) has the technical details.

## Troubleshooting

Start with **Check connection** in **Connection help**, under **Can't find Nearside?** or in **Mirror tools**. It checks Windows network and Bluetooth support and reports the receiver and pairing state. It cannot confirm what your iPhone sees.

| Problem                                                                      | What to try                                                                                                                                                                                                                                                                          |
| ---------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| The PC is missing from iPhone Bluetooth settings                             | Check that the desktop's external Wi-Fi/Bluetooth antenna is attached, even on Ethernet. Connecting the antenna resolved discovery on the test PC. Keep one instance of Nearside open and check **Settings → Accessibility → Touch → AssistiveTouch → Devices → Bluetooth Devices**. |
| The iPhone says **Connected** but Nearside still asks you to select the PC   | Check for a second entry with the PC's name in **Settings → Bluetooth**. Both entries may need pairing. Only accept requests you can verify on your own devices.                                                                                                                     |
| The pointer moves but clicks do nothing                                      | Check the main **AssistiveTouch** switch first. Hover over **Input active** just after clicking to check for **Pointer release sent**. This confirms Windows sent the release. Only the phone can show whether the click took effect.                                                |
| Scrolling fails, the pointer stops working or **Re-pair Bluetooth** persists | iOS may have [cached an old report map](https://github.com/onehumanbeing/esp32-iphone-agent/issues/203). Forget the PC in iPhone Bluetooth settings and pair it again with Nearside running. Verify the pairing prompts and reselect **Precise** if prompted.                        |
| Bluetooth was interrupted                                                    | Select **Start Bluetooth** and re-enable input.                                                                                                                                                                                                                                      |
| Taps are missed or misplaced                                                 | Follow the [touch checks](hardware-tests.md#zoom-tap-and-pointer).                                                                                                                                                                                                                   |
| The phone shows 100% battery for Nearside                                    | This is a fixed value for the externally powered virtual accessory. Nearside reads neither device's battery.                                                                                                                                                                         |

## Data on your PC

All files are under `%LOCALAPPDATA%\Nearside`.

| File            | Contents                                                                                                                                                                                                                |
| --------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `control.json`  | One profile per approved pair, stored as a digest of the AirPlay sender public key and Windows Bluetooth device ID, plus touch settings for portrait and landscape, tracked separately for a detected Duo inner display |
| `window.json`   | Window position and manual scale. An interrupted save keeps the previous settings                                                                                                                                       |
| `companion.dat` | Transfer certificate key and credential digest, protected with DPAPI                                                                                                                                                    |
| `Receiver`      | The installed receiver's key and plugin cache                                                                                                                                                                           |

The app also saves the display choice locally under a digest of the AirPlay sender key and the calibration by Windows display name and resolution. There are no global keyboard hooks, network control API, automatic captures or content logs.

## Upgrade or remove Nearside

### Upgrade

Close the Nearside window and run the new installer. Setup automatically stops the installed background MCP server when it can verify its identity. See [Local MCP access](mcp.md#end-a-session) if it can't.

- Setup removes outdated `.dll` and `.exe` files from the receiver's code folders `receiver\bin`, `receiver\lib\gstreamer-1.0` and `receiver\libexec\gstreamer-1.0`. **Do not add your own there.** Other files stay.
- If a file is in use, Setup asks you to close the program and retry. If you cancel, Setup ends with an error. A silent setup ends with an error code.

### Notes for older versions

- **From a version without per-device scale:** The first device you mirror after upgrading inherits your previous scale.
- **From 0.7.x:** The installer removes the two obsolete clipboard pairing files and keeps your control and window settings. On iPhone, remove any Nearside button assignments under **AssistiveTouch → Devices → your PC** and delete the **From PC** and **To PC** shortcuts if you created them for Nearside. Keep AssistiveTouch on for Precise.
- **From 0.5.3 to 0.6.0:** The Bluetooth profile is unchanged. Use the existing pairing. If scrolling fails, see [Troubleshooting](#troubleshooting).

### Move from the manual build

Test a new mirroring session, audio, a tap and typing with the old receiver closed. A new firewall prompt or AirPlay PIN is expected. Setup does not import old keys or change firewall rules.

If you installed MSYS2 only for Nearside, back up anything you want to keep under `C:\msys64`, especially `home`, then uninstall MSYS2 through **Settings → Apps → Installed apps**. The UCRT64 tools and packages from the manual build live inside that installation. Keep shared developer tools if other projects use them.

### Uninstall

Clear approvals in **Connection help** if desired, quit the app and uninstall it from **Settings → Apps → Installed apps**.

Uninstalling clears launch at sign-in, AirPlay standby and the Windows transfer pairing. Other local settings, saved approvals, receiver keys and captures remain and survive reinstalls.
