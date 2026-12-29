# User guide

- [Set up](#set-up)
- [Connections](#connections)
- [Control](#control)
- [Display size](#display-size)
- [Mirror tools](#mirror-tools)
- [Preferences](#preferences)
- [Local transfers](#local-transfers)
- [Troubleshooting](#troubleshooting)
- [Data on your PC](#data-on-your-pc)
- [Update or uninstall](#update-or-uninstall)

To let an assistant on your PC use the mirror, see [MCP server](mcp.md).

## Set up

Download `Nearside-Setup-win-x64.exe` from [GitHub Releases](https://github.com/janpgu/nearside/releases). The Windows preview is unsigned, so Windows may show **Unknown publisher** or a SmartScreen warning. Follow the checksum instructions on the release page before installing.

1. **Install Nearside.** Run `Nearside-Setup-win-x64.exe`. It installs for your user account and includes the AirPlay receiver.
2. **Connect.** Choose **Connect iPhone**. If Windows asks about UxPlay, allow it on private networks only. On the iPhone, open **Control Center → Screen Mirroring**, choose **Nearside** and enter the code if asked. After three wrong codes, stop the receiver and connect again for a new one.
3. **Pair Bluetooth.** Choose **Pair iPhone**. Open **Settings → Bluetooth** on the iPhone, select your PC and confirm the pairing on both devices. You can skip this step if you only want to mirror.
4. **Allow control.** Turn on **Settings → Accessibility → Touch → AssistiveTouch** on the iPhone. In Nearside, check that the paired device is the one you see, then choose **Allow & remember**.

The next time you connect the same phone, Nearside restores control automatically.

## Connections

**Disconnect** ends both the picture and Bluetooth. Nearside mirrors one device at a time.

### System tray

Minimizing Nearside sends it to the tray, except while recording. Click the tray icon to restore the window, or right-click it for **Connect iPhone**, **Launch at sign-in** and **Quit**. Closing the window quits the app.

### AirPlay standby

Turn on **Preferences → Keep AirPlay ready in the tray** to make Nearside available in Screen Mirroring whenever it is running. The window opens when a picture arrives. You still enable control yourself.

**Stop receiver** or **Disconnect** pauses standby until you connect again or restart the app. Use standby only on networks you trust.

### Automatic reconnection

If the mirror drops, Nearside waits up to 90 seconds for the phone and restarts the receiver up to three times. It does the same after Windows wakes up or changes networks. Choose Nearside in Screen Mirroring again if the picture does not return.

To cancel, choose **Disconnect**. To turn this off, open **Preferences → Connection**.

### Notifications

Nearside can show silent Windows notifications when a background connection starts, drops or recovers. They contain no phone name, code or preview.

## Control

The bar below the picture has **Home**, **App switcher**, the **Control** switch and **Control settings**.

### Pause or stop

- Press <kbd>Esc</kbd> to turn off input. Choose **Enable input** to continue.
- Switching to another window pauses input and releases any held click. Your first click back in the picture goes to the phone, so use Alt+Tab or the title bar if you do not want to tap.
- Rotating, folding or resizing releases held touches and pauses input until the new picture is ready.
- Losing the Bluetooth connection stops control.
- **Forget this device** in **Control settings** removes the approval. It does not remove the Bluetooth pairing.

If Bluetooth cannot keep up, drags skip positions in between but end in the right place. Control stops if clicks or keys would be lost.

### Modes

| Mode                  | Setting on the iPhone                                       | Description                                                |
| --------------------- | ----------------------------------------------------------- | ---------------------------------------------------------- |
| **Precise** (default) | **AssistiveTouch** on                                       | Clicks land where you point. Supports drags and scrolling. |
| **Zoom tap**          | **Settings → Accessibility → Zoom** on, magnification at 1× | Sends touches. On an iPhone Duo, use the outer display.    |
| **Pointer**           | **AssistiveTouch** on                                       | Moves the iPhone pointer like a mouse. Scrolls vertically. |

Change the mode in **Control settings** and choose **Apply changes**. Nearside remembers your choice for each display and orientation.

- To toggle AssistiveTouch with a triple-click of the side or Home button, select only **AssistiveTouch** under **Settings → Accessibility → Accessibility Shortcut**.
- For a button next to Screen Mirroring, create a shortcut in **Shortcuts** with the **Set AssistiveTouch** action. Tap **Turn** and choose **Toggle**. Name it **Toggle AssistiveTouch**, then [add it to Control Center](https://support.apple.com/en-ca/guide/shortcuts/apd06a9201d4/ios) using **Add a Control → Shortcut → Choose**. Tap it once when you start mirroring and again when you finish.
- To hide the AssistiveTouch menu, turn off [Always Show Menu](https://support.apple.com/en-mide/guide/iphone/iph96b21954/27/ios/27) and leave **AssistiveTouch** on.
- If the pointer moves in the wrong direction, press **Ctrl+R** to rotate the mapping by 90°. In **Zoom tap**, this reverses the direction.
- In **Pointer** mode, watch the iPhone pointer. It can drift from the Windows pointer.

If the picture includes black bars, choose the phone's shape under **Control settings**: **11 × 16** for a wide display, **9 × 19.5** for a tall one or **9 × 16** for older models.

### Keyboard

Nearside sends physical keys, so set the same hardware keyboard layout on both devices. AltGr acts as the right Option key. By default, **Ctrl+C** and **Ctrl+V** use the phone's clipboard.

To paste from Windows, enable **Preferences → Mirror keyboard → Use Ctrl+V to type Windows text on the phone**. Copy on Windows, focus the destination field in the mirror and press **Ctrl+V**. Nearside types the text over Bluetooth. The phone's clipboard stays unchanged. **Ctrl+Shift+V** still pastes from the phone and **Ctrl+C** still copies there.

**Paste layout → Automatic (Windows)** follows the Windows layout active in Nearside at each paste. Nearside can't read the iPhone's hardware layout. If the two differ, choose a matching installed Windows layout or **US (built-in)** under **Paste layout**. This affects Windows paste only. If you remove a selected layout, choose another before pasting again.

Use one line of up to 128 characters. Nearside checks the whole line before typing. Accents available on a single key work, including with Shift. Some AltGr symbols differ on iPhone because iOS uses Option. For exact text, accents that need multiple keys, emoji, multiple lines or pictures, use [Shared clipboard](#shared-clipboard).

The phone can apply autocorrect or capitalization. **Esc** or switching windows stops typing and leaves any characters already entered.

### Scrolling and gestures

- Swipe sideways with two fingers on a precision touchpad to swipe across the picture.
- Assign the mouse side buttons to **Home**, **App switcher** or an edge swipe under **Preferences → Mouse and trackpad**.
- Adjust the speed on the iPhone under **Settings → Accessibility → Pointer Control → Scrolling Speed**.

### Pointer entry (experimental)

Pointer entry moves the iPhone pointer when your cursor rests against the left or right edge of the monitor. Choose the side in the mirror tools while using **Precise**, and keep Nearside focused. It never clicks.

While it is on, clicking during a long assistant action can end control.

## Display size

The window keeps the shape of the phone while you resize it. Nearside remembers its position, and the scale for each device.

Choose the ruler in the header to show the phone at its actual size:

- **iPhone Duo** is detected from the picture. If detection is wrong, select the inner or outer display.
- For other devices, choose an iPad model or enter the screen diagonal under **Other screen**.
- To calibrate, match the line on screen to a ruler and choose **Apply size**. Repeat this for each monitor.
- **1:1** returns to actual size.

## Mirror tools

Open **…** in the header of the mirror.

### Window modes

- **Always on top** keeps the window above others.
- **Borderless** (F11) hides the frame. Move to the top or bottom edge to show the controls.
- **Full screen** fills the monitor without cropping.
- **Picture in picture** (F10) opens a small window in the corner. **Exit picture in picture** restores the previous size.
- **Click through** passes clicks to the app behind the mirror. Click the tray icon to turn it off.

These modes reset when you disconnect.

### Screenshots

**Screenshot** (F8) saves a PNG to **Pictures → Nearside** and copies it to the clipboard. It contains only the phone's picture.

### Recording

**Record screen** (F9) saves a video to **Videos → Nearside**. Choose **Stop** to finish. Disconnecting or closing Nearside also saves the recording.

- Choose WebM or MP4, the quality and optional audio under **Preferences → Recording**. These choices reset when you quit.
- Audio comes from the mirror only. The microphone and other apps are never recorded. Muting the mirror may also mute the recording.
- The size is fixed when recording starts. If you rotate the phone, the picture is fitted inside.
- If a recording fails, the warning names any partial file that was saved. It stays visible after disconnecting until you dismiss it or another recording finishes.

### Performance

**Performance** shows the frame rate, decoder queue and frame times of the last four seconds. A still picture sends few frames.

## Preferences

Open **Preferences** with the gear on the welcome screen or from the mirror tools.

**Audio output** under **Sound** selects where the mirror plays. The change applies to the next connection. **Mirror volume** and **Mute** do not affect other apps.

**Keyboard shortcuts** can be changed or turned off. They work only while the mirror is focused.

| Default | Action                            |
| ------- | --------------------------------- |
| F6      | Home, if control is on            |
| F7      | App switcher, if control is on    |
| F8      | Take a screenshot                 |
| F9      | Start or stop recording           |
| F10     | Turn picture in picture on or off |
| F11     | Turn borderless mode on or off    |

## Local transfers

The companion for iPhone and iPad sends text, images and files to and from your PC. It works without mirroring or Bluetooth. This feature is a preview, and you currently need to [build the companion](development.md#companion-app) yourself.

### Pair

1. Open **Transfers** in Nearside and choose **Start transfers**. If the suggested network is wrong, change it under **Connection**.
2. In the companion, tap **Scan pairing code** and scan the QR code within 90 seconds. Allow access to the camera and the local network.
3. Approve on Windows if both six-digit codes match.

To remove a pairing, choose **Forget phone** in Nearside and **Forget PC** in the companion.

### Shared clipboard

After pairing, open **Transfers → Shared clipboard** on Windows. Check the address and choose **Enable shared clipboard**. Use only a trusted network marked **Private** in Windows. Nearside can now run in the tray with Transfers closed. The paired device can read or replace clipboard text and images, including passwords, without another Windows prompt. Only enable this for a device you control.

In **Shortcuts** on the iPhone, create the shortcuts you need. Connect the output of the first action to the second. Enable **Local Only** in **Copy to Clipboard** to keep the result off other Apple devices.

| Shortcut | First action | Second action |
| --- | --- | --- |
| Text from PC | Nearside → Get Windows Text | Copy to Clipboard |
| Text to PC | Get Clipboard | Nearside → Send Text to Windows |
| Image from PC | Nearside → Get Windows Image | Copy to Clipboard |
| Image to PC | Get Clipboard | Nearside → Send Image to Windows |

Run each once while unlocked and allow the requested access. In **Settings → Accessibility → Touch → [Back Tap](https://support.apple.com/guide/shortcuts/apd897693606/ios)**, assign **Double Tap** to Text from PC and **Triple Tap** to Text to PC. You can also assign a shortcut to the Action Button or Control Center on supported devices.

- Copy on Windows, double-tap the back of the iPhone, then paste in the destination app.
- Copy on the iPhone, triple-tap its back, then press **Ctrl+V** in a Windows app.

Each shortcut transfers a single item when you run it. Neither app monitors clipboard changes. Sharing pauses while Windows is locked or the selected address is unavailable on a Private network. If the PC address changes, turn sharing off, select the new address under **Connection**, then enable it again. Update **Paired PC → PC address** on the iPhone too.

Choose **Turn off shared clipboard** to revoke access. **Forget phone** also removes it. Manual transfers, including files, still use the steps below.

### Send to the phone

Choose **Send clipboard** or **Choose a file**, or drop a file on the panel and confirm. The item appears in the companion for 90 seconds. Tap **Copy to clipboard** or **Save or share** to accept it.

### Send to the PC

Choose **Receive from device** in Nearside. In the companion, paste, choose a file or pick a photo, then approve the request on Windows. Files are saved to **Downloads → Nearside**.

Windows treats received files like downloads and may warn before opening them. Drives formatted with FAT or exFAT cannot store this mark, and Nearside tells you if it is missing.

### Limits

| Item                     | Limit                                       |
| ------------------------ | ------------------------------------------- |
| Text                     | 1 MiB                                       |
| Image from the clipboard | 16 MiB, 16 megapixels, 8192 pixels per side |
| File                     | 256 MiB                                     |

- Keep both apps open for manual transfers. Send one item at a time.
- Sending a file needs temporary space on the sending device for a copy of the file. Edits made while waiting for approval won’t be sent.
- If delivery is unconfirmed, check the receiving device before sending again to avoid duplicates.
- A transfer stops after 30 seconds without progress. Start it again yourself if you want to retry.
- Names with hidden, control or reserved characters are rejected.
- Photos and videos can contain location data.

### Privacy

- Manual transfers stop when you close the panel. Shared clipboard stays available while Nearside runs if you enabled it.
- The QR code tells the phone which certificate to trust, and all traffic uses TLS 1.3.
- The phone stores its credentials in the Keychain. Windows protects the PC's credentials with DPAPI.
- The companion has no analytics, tracking or servers.

See the [transfer protocol](transfer-protocol.md) for the details.

## Troubleshooting

Start with **Check connection** under **Connection help**. It checks your network, Bluetooth, the receiver and the pairing.

| Problem                                                         | What to try                                                                                                                                                                      |
| --------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Nearside is missing from Screen Mirroring                       | Connect both devices to the same network and allow UxPlay on private networks in the Windows firewall.                                                                           |
| The PC is missing from Bluetooth settings                       | Attach the PC's Wi-Fi and Bluetooth antenna, even if you use Ethernet. Also look under **Settings → Accessibility → Touch → AssistiveTouch → Devices → Bluetooth Devices**.      |
| The iPhone is connected but Nearside still asks you to pair     | Look for a second entry with the PC's name under **Settings → Bluetooth** and pair it too.                                                                                       |
| The pointer moves but clicks do nothing                         | Check that **AssistiveTouch** is on.                                                                                                                                             |
| The Duo pointer reaches the edge too early in **Precise** mode  | Try unfolding the Duo and folding it again, or the reverse if it’s already open. Check the pointer at the center and edges of the mirror.                                        |
| Scrolling fails or **Re-pair Bluetooth** stays visible          | Forget the PC on the iPhone and pair it again while Nearside is running. iOS can keep [outdated Bluetooth data](https://github.com/onehumanbeing/esp32-iphone-agent/issues/203). |
| Bluetooth was interrupted                                       | Choose **Start Bluetooth**, then enable input.                                                                                                                                   |
| The picture is frozen                                           | Stop input and reconnect. Nearside cannot detect every frozen picture.                                                                                                           |
| The phone shows 100% battery for Nearside                       | This is a fixed value. The virtual mouse and keyboard have no battery.                                                                                                           |
| Transfers stopped because Windows no longer accepts connections | Check your network and start Transfers again.                                                                                                                                    |

## Data on your PC

Nearside keeps its data in `%LOCALAPPDATA%\Nearside`:

| File            | Contents                                                        |
| --------------- | --------------------------------------------------------------- |
| `control.json`  | Approved devices, stored as digests, and their control settings |
| `window.json`   | Window position and scale                                       |
| `companion.dat` | Transfer credentials, protected with DPAPI                      |
| `Receiver`      | AirPlay pairing key and plugin cache                            |

Nearside does not log your input, screen content or clipboard.

## Update or uninstall

To update, close Nearside and run the new installer. If a file is in use, close the program that uses it and choose **Retry**. Builds with an update feed also check for updates themselves. Choose **Install and restart** when one is available.

Setup removes outdated `.dll` and `.exe` files from the `receiver` folder, so do not add your own there.

To uninstall, open **Settings → Apps → Installed apps**. This also removes the transfer pairing and turns off launch at sign-in and standby. Your other settings, approvals, screenshots and recordings stay. To remove approvals first, clear them under **Connection help**.
