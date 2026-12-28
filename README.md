<img src="assets/icon.svg" width="64" height="64" alt="">

# Nearside

Nearside is a Windows 11 x64 experiment for viewing and controlling an unlocked iPhone in one window. You start Screen Mirroring on the phone. Mirroring and control need no companion app, jailbreak, Developer Mode, Apple ID, cloud account or stored phone passcode.

An optional [SwiftUI companion](docs/user-guide.md#local-transfers-preview) sends text, images and files between the PC and an iPhone or iPad. It works independently of mirroring.

## Status and limits

- **Tested on hardware:** On the Windows 11 test PC, **Precise** clicks and scrolling worked on the iPhone Duo with AssistiveTouch on. Clicks worked folded and unfolded. **Zoom tap** worked only on the outer display.
- **Not yet tested on devices:** Standby, wake recovery, switching devices, full screen, side buttons, recording, audio isolation, physical sizing and latency. The companion also has [open device checks](docs/hardware-tests.md#local-transfers).
- Nearside cannot provide a private locked-phone session.
- Bluetooth delivery cannot confirm that iOS acted on an input. Check the picture.
- Nearside cannot detect every frozen picture. Stop input if the image stalls.
- Installers from CI are unsigned test builds. There is no public App Store build of the companion.

## Requirements

- Windows 11 x64 with a current [WebView2 runtime](https://developer.microsoft.com/microsoft-edge/webview2/) that decodes H.264. Windows 11 normally includes it.
- A trusted private network shared with the phone.
- For control, a Bluetooth adapter with the [LE peripheral role](https://learn.microsoft.com/uwp/api/windows.devices.bluetooth.bluetoothadapter.isperipheralrolesupported). Windows must allow a local HID service. Mirroring works without Bluetooth.
- For transfers, a device with iOS or iPadOS 17 or later.

## Quick start

1. Run `Nearside-Setup-win-x64.exe`. See [test builds](docs/releasing.md#download-a-windows-test-build) for downloads.
2. Choose **Connect iPhone**. If Windows asks, allow UxPlay on your private network only.
3. On the iPhone, open **Control Center → Screen Mirroring → Nearside** and enter the displayed code if prompted. The picture appears automatically.
4. For control, choose **Pair iPhone** if shown, select the PC's name in iPhone **Settings → Bluetooth** and verify the pairing requests.
5. Turn on **Settings → Accessibility → Touch → AssistiveTouch** on the iPhone. In Nearside, confirm that the paired device is the mirrored phone and choose **Allow & remember**.

Press **Esc** to turn off input at any time. The [user guide](docs/user-guide.md) covers each step, reconnecting and troubleshooting.

## Features

- **Mirroring** with picture in picture, borderless and full-screen modes, and physical-size display.
- **Control** through a Bluetooth pointer, touch digitizer and keyboard, remembered per approved phone.
- **Screenshots and recordings** saved locally, with optional audio from the mirror only.
- **Tray standby** and limited automatic recovery after a dropped connection.
- **Local transfers** (preview) of one approved item at a time, up to 256 MiB per file.
- **Local MCP access** (experimental) for an agent on the same PC, approved per session.

## Security and privacy

- Control needs your approval for each pair of AirPlay sender and Bluetooth device. A changed identity needs approval again.
- There are no global keyboard hooks, network control API, automatic captures or content logs.
- Switching windows pauses manual input and releases a held press.
- MCP access starts off. **Only approve a trusted client.** Screenshots can include notifications and private content, and your client may forward them to its AI provider. See [Local MCP access](docs/mcp.md).
- Transfers run over TLS 1.3 on your local network, pinned to the PC you paired. Each item needs your action or approval. The companion has no analytics, tracking or server storage.

## Documentation

| Document                                       | Contents                                                                      |
| ---------------------------------------------- | ----------------------------------------------------------------------------- |
| [User guide](docs/user-guide.md)               | Setup, control, display size, capture, transfers, troubleshooting and removal |
| [Local MCP access](docs/mcp.md)                | Connecting an agent, grants, tools and limits                                 |
| [Architecture](docs/architecture.md)           | Components, their owners and input delivery                                   |
| [Transfer protocol](docs/transfer-protocol.md) | Messages, limits and compatibility of local transfers                         |
| [Development](docs/development.md)             | Setup, checks, CI and performance measurements                                |
| [Releasing](docs/releasing.md)                 | Installer, signing, update feed and TestFlight                                |
| [Hardware tests](docs/hardware-tests.md)       | Manual checks with real devices                                               |
| [Changelog](CHANGELOG.md)                      | Changes by version                                                            |

## Development

Nearside uses Rust, Tauri 2, React and TypeScript. Install Node.js 24, rustup and the [Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/). Live mirroring also needs the [packaged receiver](docs/development.md#set-up-windows).

```sh
npm ci
npm run tauri dev
npm run lint
npm test
npm run build
```

See [Development](docs/development.md) for the Rust checks and all other tests.

## License and credits

Nearside uses the [MIT license](LICENSE).

- The HID descriptor and touch sequence adapt [IceScreenTouch](https://github.com/shinplaster/IceScreenTouch/blob/7d30b0f4ee1bbde677146929659a29b0752cac09/docs/ARCHITECTURE.md) by Shin-plaster ([notice](THIRD-PARTY-NOTICES.txt)).
- Precise adapts the absolute mouse report and click timing from [iPhone Use](https://github.com/xhoantran/iphone-use/tree/bc0fe36e78ec5a3af095c813574e3a8b7bbea4dd) by NewWave AI ([MIT notice](THIRD-PARTY-NOTICES.txt)).
- The installer includes [UxPlay](https://github.com/FDH2/UxPlay/blob/026f9ba0a59d41002958e32f594c50d4be12c687/LICENSE) as a separate GPLv3 process with a [Windows patch](packaging/windows/uxplay.patch). Its runtime libraries remain separate DLLs. See `receiver/licenses` in the installation for component notices.

[Architecture](docs/architecture.md#input-timing-and-origins) lists the adapted files and what changed.
