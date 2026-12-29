<div align="center">
  <img src="assets/icon.svg" width="88" height="88" alt="">
  <h1>Nearside</h1>
  <p>Mirror and control your iPhone from Windows 11.</p>
  <img src="docs/images/welcome.png" width="320" alt="Nearside welcome screen with a Connect iPhone button">
  &nbsp;
  <img src="docs/images/connect.png" width="320" alt="Nearside showing an AirPlay code and the steps to connect">
</div>

## Overview

Nearside shows your iPhone in a window on your PC and lets you use it with your mouse and keyboard. The picture arrives over AirPlay, and input goes back over Bluetooth. There is nothing to install on the phone, and no account, cloud service or jailbreak is involved.

An optional [companion app](docs/user-guide.md#local-transfers) for iPhone and iPad adds clipboard and file transfers over your local network.

> [!NOTE]
> Nearside is in early development. Mirroring and control have been tested with an iPhone Duo. Other iPhones and some features have had little testing on real devices.

## Features

- **Mirroring** in a window that follows the phone's shape, with picture in picture, borderless, full-screen and actual-size modes
- **Control** with mouse, keyboard, scroll wheel and touchpad, remembered for each phone you approve
- **Screenshots and recordings**, with optional audio from the phone only
- **Automatic reconnection** and an AirPlay standby mode in the system tray
- **Local transfers** of text, images and files up to 256 MiB, with optional [clipboard shortcuts](docs/user-guide.md#shared-clipboard)
- **MCP server** (experimental) that lets an assistant on the same PC see and operate the mirror, with your approval for every session

## Requirements

- Windows 11 (x64) with the [WebView2 runtime](https://developer.microsoft.com/microsoft-edge/webview2/), which Windows 11 normally includes
- A trusted network shared by the PC and the phone
- For control, a Bluetooth adapter that supports the [LE peripheral role](https://learn.microsoft.com/uwp/api/windows.devices.bluetooth.bluetoothadapter.isperipheralrolesupported)
- For transfers, iOS or iPadOS 17 or later

## Getting started

**[Download the Windows x64 preview](https://github.com/janpgu/nearside/releases/tag/v0.15.0-preview.1)**

The installer is unsigned. Windows may show **Unknown publisher** or a SmartScreen warning. Check the SHA-256 hash against the release notes before running it.

1. Run `Nearside-Setup-win-x64.exe`.
2. Choose **Connect iPhone**. If Windows asks about network access, allow private networks only.
3. On the iPhone, open **Control Center → Screen Mirroring** and choose **Nearside**.
4. To control the phone, turn on **Settings → Accessibility → Touch → AssistiveTouch**, pair the PC under **Settings → Bluetooth**, then choose **Allow & remember** in Nearside.

Press <kbd>Esc</kbd> at any time to stop sending input. The [user guide](docs/user-guide.md) covers everything else.

## Privacy and security

- Mirroring, control and transfers stay between your devices. Nearside collects no analytics.
- Control needs your approval for each phone and stops when the connection changes.
- Nearside only handles input while its window is focused. It installs no global keyboard hooks.
- Transfers use TLS 1.3, pinned to the PC you paired. Shared clipboard is off by default. Enabling it lets the paired device read and replace clipboard text and images while Windows is unlocked. Files still require approval.
- MCP access is off until you start it. Screenshots may contain private content, and your client may send them to its AI provider.

To report a vulnerability, see the [security policy](SECURITY.md).

## Development

Nearside is built with Rust, [Tauri 2](https://v2.tauri.app/), React and TypeScript. The companion uses SwiftUI.

```sh
npm ci
npm run tauri dev
```

[Development](docs/development.md) explains the setup and the test suites. [Architecture](docs/architecture.md) describes how the parts fit together. You can also [build the installer](docs/releasing.md#build-the-windows-installer) or download a [test build](docs/releasing.md#test-builds).

## Documentation

- [User guide](docs/user-guide.md)
- [MCP server](docs/mcp.md)
- [Architecture](docs/architecture.md)
- [Transfer protocol](docs/transfer-protocol.md)
- [Development](docs/development.md)
- [Device testing](docs/device-testing.md)
- [Releasing](docs/releasing.md)
- [Changelog](CHANGELOG.md)

## License

Nearside is available under the [MIT license](LICENSE). It builds on the work of others:

- [UxPlay](https://github.com/FDH2/UxPlay) receives AirPlay. It ships as a separate GPLv3 program with a [small patch](packaging/windows/uxplay.patch).
- [IceScreenTouch](https://github.com/shinplaster/IceScreenTouch) by Shin-plaster is the basis for the touch descriptor and touch sequence.
- [iPhone Use](https://github.com/xhoantran/iphone-use) by NewWave AI is the basis for the absolute mouse report and click timing.

See [third-party notices](THIRD-PARTY-NOTICES.txt) for the full license texts.

Nearside is an independent project and is not affiliated with Apple. iPhone, iPad, iPadOS and AirPlay are trademarks of Apple Inc.
