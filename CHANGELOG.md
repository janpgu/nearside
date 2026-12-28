# Changelog

This file follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Dates are those of the commits that set each version. No version has a Git tag. Versions 0.2.0 to 0.8.0 changed their number within feature commits and are not listed.

## Unreleased

These changes are covered by automated tests only and have not been checked on hardware.

### Added

- Files received on Windows are marked as downloaded from the internet, where the drive supports it.
- The companion explains when it cannot receive an item and keeps watching for the next one.
- A [transfer protocol specification](docs/transfer-protocol.md), a changelog and separate guides in `docs`.

### Changed

- Transfers stop after 30 seconds without progress, and larger files get more time in total. Both apps need the update.
- Setup reports an error if it cannot replace or remove a file that is in use. Silent setup previously skipped the file and reported success.
- Installer and TestFlight releases require the complete checks for the same commit. All builds use a pinned Rust version.

### Fixed

- Hovering over the mirror while an agent types or swipes no longer ends control or the MCP session.
- Fast motion in Pointer mode no longer falls short.
- A short stall leaves silence in a recording's audio instead of ending the recording.
- A failed recording names the partial file it saved.
- Network errors no longer end a transfer session as an expired code. If Windows stops accepting connections, the panel gives the reason.
- A silent device on the network no longer blocks others from connecting for transfers.
- Filenames with joined emoji can be transferred. Names with hidden or direction-changing characters are rejected.
- Upgrades remove receiver plugins and libraries that the new version no longer uses.
- An interrupted save no longer damages the window settings.

## 0.15.0 - 2026-12-28

Includes later changes on `main` that kept this version number.

### Added

- Optional iPhone and iPad companion for sending text, images and files over the local network, with approval on Windows (preview).
- Transfer progress, cancellation and explicit retries.
- Companion layouts for iPhone Duo and iPad windows.
- Automatic display of pending items in the paired companion.
- Downloadable Windows test installers and internal TestFlight builds.

### Changed

- New icon, wordmark and colors.
- Manual mirror scale is remembered per device.
- Connection status and setup help are in one place.
- Transfers suggest the active Windows network and remember the last verified address.

### Fixed

- Recovery after network and decoder interruptions, including network changes while a VPN stays connected.

### Removed

- The earlier .NET prototype.

## 0.14.0 - 2026-12-28

### Added

- Control settings for each approved pair of phone and Bluetooth device.
- Optional AirPlay standby in the Windows tray.
- Full-screen mode.
- Mouse side buttons for Home, App switcher and edge swipes.

### Changed

- Less background activity while the receiver is idle.
- Uninstalling clears AirPlay standby.

### Fixed

- Recovery after waking Windows and after interrupted Bluetooth links.
- Mirror size when moving between displays.
- Mouse side buttons no longer trigger browser navigation.

### Removed

- Text extraction from the mirror.

## 0.13.0 - 2026-12-27

### Added

- MP4 recording, optional mirror audio and selectable bitrates.
- Picture in picture with optional click-through.
- Customizable keyboard shortcuts.
- Local text extraction from a selected mirror region.

### Changed

- Recording copies fewer frames.

## 0.12.0 - 2026-12-27

### Added

- Limited automatic recovery of dropped mirrors.
- Horizontal trackpad gestures and smoother pointer scrolling.
- Optional Windows notifications for background mirroring.
- Preferences for connections and gestures that persist between launches.
- Update checks every six hours in builds with an update feed.
- Verification of Windows signatures when packaging releases.

## 0.11.0 - 2026-12-27

### Added

- Tray icon and launch at sign-in.
- Selectable Windows audio output for the mirror.
- MCP session durations and recent activity.
- Signed updates, installed on request.
- First-connection guide with network and Bluetooth checks.
- Mirror performance panel.

## 0.10.3 - 2026-12-27

### Fixed

- Setup stops verified background MCP servers before updating.

## 0.10.2 - 2026-12-27

### Fixed

- The full phone display stays usable in borderless mode.

## 0.10.1 - 2026-12-27

### Changed

- Approved MCP control stays active when you switch windows.

## 0.10.0 - 2026-12-27

### Added

- Local MCP access for viewing and controlling the mirror, approved per session.

## 0.9.4 - 2026-12-27

### Added

- Screenshots are also copied to the Windows clipboard.

## 0.9.3 - 2026-12-27

### Fixed

- Stalled Bluetooth operations time out and end the input session.
- Closing Nearside during a recording saves its final part.

## 0.9.2 - 2026-12-27

### Fixed

- Disconnect and Esc work while input is backed up.
- Failed releases are retried without repeating a press.
- Recording ends cleanly if drawing a frame fails.

## 0.9.1 - 2026-12-27

### Changed

- Keyboard input sends physical keys, including AltGr, instead of translating them to a US layout.

## 0.9.0 - 2026-12-26

### Added

- Borderless and always-on-top modes.
- Full-resolution screenshots.
- WebM recording.
- Mirror volume and mute, independent of Windows.
- Swiss German and German keyboard input.
- Optional pointer entry from a monitor edge.
