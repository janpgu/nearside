<img src="assets/icon.svg" width="64" height="64" alt="">

# Nearside

A Windows 11 x64 experiment for viewing and controlling an unlocked iPhone. Start Screen Mirroring yourself. Nearside displays a running [UxPlay](https://github.com/FDH2/UxPlay) window through [Windows desktop composition](https://learn.microsoft.com/windows/win32/dwm/thumbnail-ovw) and presents the PC as a Bluetooth LE keyboard, touch digitizer and mouse.

No iPhone app, jailbreak, Developer Mode, Apple ID, cloud account or stored phone passcode is required by this design. It does not provide a private locked-phone session.

Testing on one Windows 11 PC with UxPlay 1.74 confirmed mirroring, Bluetooth pairing, accurate portrait taps with **Full frame** and basic keyboard input. Landscape accuracy, other keyboard layouts and latency remain unverified. Use a non-sensitive test screen.

## Try it on Windows

1. **Start the receiver.** Put both devices on the same trusted private network. Use [UxPlay 1.74's Windows build instructions](https://github.com/FDH2/UxPlay/blob/026f9ba0a59d41002958e32f594c50d4be12c687/README.md#building-uxplay-on-microsoft-windows-using-msys2-with-the-mingw-64-compiler) with MSYS2 UCRT64, built-in mDNS and GStreamer including the bad, good and libav plugins. From its build directory in UCRT64, run

   ```sh
   ./uxplay.exe -n Nearside -nh -pin -key -nofreeze -vs d3d11videosink -vsync no
   ```

   Allow the receiver only on the private network. Choose **Control Center → Screen Mirroring → Nearside** and enter the receiver's random PIN when prompted. Keep the video window restored. UxPlay manages its own pairing key and terminal output.

2. **Open Nearside.** Launch the extracted `Nearside.exe` or run `dotnet run --project src/Nearside` with the .NET 10 SDK. Choose **Attach UxPlay**. Only one receiver process should be running. Verify that the picture updates. A minimized, resized or replaced receiver window may require reattaching. Nearside cannot detect a frozen stream or a change of sender within the same window.

3. **Pair for control.** Choose **Start Bluetooth** and allow about three seconds for Windows to start advertising. When Nearside shows the PC name, select it in iPhone **Settings → Bluetooth** and verify the pairing prompts. If advertising fails, check the status and Windows error shown in Nearside. The adapter must support the [LE peripheral role](https://learn.microsoft.com/uwp/api/windows.devices.bluetooth.bluetoothadapter.isperipheralrolesupported) and Windows must allow a local HID service. Mirroring works independently of Bluetooth.

4. **Try a tap.** Enable **Settings → Accessibility → Zoom** on the phone and leave magnification at 1×. Start with **Zoom tap**, **Portrait** and **Full frame**. Check that the paired name matches the phone you see. AirPlay and Bluetooth are independent. Choose **Enable input** and click **7**, **9** and **÷** in Calculator to test the left, center and right columns. Try basic US-layout typing with Shift, arrows, space, Enter and Backspace in a blank note.

5. **Stop with Esc** or switch windows. Input requires focus, explicit enablement and one paired subscriber. A pending press can finish with its matching release to prevent stuck keys. Changes to subscriptions disarm control. **Stop Bluetooth** ends advertising. Stop Screen Mirroring separately and exit UxPlay when finished. Nearside has no global keyboard hooks, network control API, recording or content logs.

## Hardware checks

- If the PC is missing from iPhone Bluetooth settings, check that the desktop's external Wi-Fi/Bluetooth antenna is attached, even on Ethernet. Connecting the antenna resolved discovery on the test PC. Keep one instance of Nearside open and check **Settings → Accessibility → Touch → AssistiveTouch → Devices → Bluetooth Devices**.
- **Started** means Windows accepted the broadcast. **Partial** means Windows omitted some data. Neither confirms the iPhone received it. If the iPhone says **Connected** but Nearside still shows **No subscribers**, check for a second entry with the PC's name in **Settings → Bluetooth**. Both entries may need pairing. Only accept requests you can verify on your own devices.
- Nearside publishes the [Bluetooth HID profile’s Battery Service](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/hogp_v1-2_1777405843/HOGP_v1.2/out/en/index-en.html) where supported. Its fixed 100% represents the externally powered virtual accessory. Nearside reads neither device’s battery. If Windows blocks the Battery Service, Nearside still attempts HID alone.
- **Full frame** maps the entire UxPlay video window. Nearside's own margins always ignore clicks. If UxPlay itself adds black bars, press **Esc** and choose the phone's portrait ratio to exclude those bars. Use **11 × 16** for a wider display, **9 × 19.5** for a tall display or **9 × 16** for a classic widescreen display. The presets assume a centered, uncropped picture.
- Test center and corner targets again after resizing Nearside. After rotating the phone, disarm and choose **Top left** or **Top right** according to the physical top edge.
- If Zoom taps fail, try **Pointer** with [AssistiveTouch](https://support.apple.com/en-us/111775) enabled. Move within the picture and click where the **iPhone pointer** lands. Relative movement and acceleration can separate the two cursors.
- Test Esc, Alt+Tab, Bluetooth loss, a second subscriber and closing UxPlay. Confirm that typing stays local and control requires re-enabling. Check Windows build, adapter/driver, iPhone model, iOS version and receiver version when reporting results.
- Film the mouse and mirror together at 120 fps. Count frames from click to visible change over 20 taps and report median and p95. **Under 150 ms** is a goal.

<details>
<summary>Build the external receiver in an updated MSYS2 UCRT64 shell</summary>

```bash
pacman -S --needed git mingw-w64-ucrt-x86_64-{gcc,cmake,ninja,pkgconf,libplist,openssl,gstreamer,gst-plugins-base,gst-plugins-good,gst-plugins-bad,gst-libav}
git clone https://github.com/FDH2/UxPlay.git
cd UxPlay
git checkout --detach 026f9ba0a59d41002958e32f594c50d4be12c687
cmake -S . -B build -G Ninja
cmake --build build
cd build
```

This revision includes mDNS discovery. No Bonjour SDK is needed. Keep using the UCRT64 shell so UxPlay can find GStreamer.

</details>

## Development

```sh
dotnet restore --locked-mode
dotnet build -c Release --no-restore
dotnet test -c Release --no-build
dotnet format --verify-no-changes --no-restore
dotnet publish src/Nearside -c Release --self-contained true -o artifacts/win-x64
```

The portable tests cover coordinate mapping, HID reports, target selection and input gating. The Windows build can be cross-compiled on Linux.

Nearside uses the [MIT license](LICENSE). Its HID descriptor adapts [IceScreenTouch](https://github.com/shinplaster/IceScreenTouch/blob/7d30b0f4ee1bbde677146929659a29b0752cac09/docs/ARCHITECTURE.md) by Shin-plaster ([notice](THIRD-PARTY-NOTICES.txt)). The [iOS 27 hardware report](https://github.com/onehumanbeing/esp32-iphone-agent/issues/277) used different hardware. Zoom acceptance can change with iOS. UxPlay is a separate GPLv3 program and is not bundled.

Next experiment after reliable control is user-triggered text and image transfer with local pairing, Shortcuts and Full Keyboard Access. First check typing conflicts and permission prompts. Screenshots, edge control, files, notifications, media and battery are later research.


