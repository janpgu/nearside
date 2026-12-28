# Architecture

Nearside uses **Rust, Tauri 2, React and TypeScript**. The packaged [UxPlay](https://github.com/FDH2/UxPlay) process sends H.264 over a private pipe. WebView2 decodes it with WebCodecs and draws the picture inside Nearside. GStreamer handles audio. Rust manages the receiver, Bluetooth LE keyboard, touch digitizer and mouse, input mapping and focus checks.

## Components

| Responsibility           | Owner                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Receiver lifecycle       | [Listener](../src-tauri/src/listener.rs) owns the child process, retry plan and live mirror. [Recovery](../src-tauri/src/recovery.rs) tracks network changes, retry delays and deadlines.                                                                                                                                                                                                                                                                                                                 |
| Connection and playback  | [useConnection](../src/useConnection.ts) translates the Rust snapshot into UI state and requests one frame at a time. Disconnect closes the decoder after Rust accepts the request. [Setup](../src/Setup.tsx) owns the guide, diagnostics and connection help.                                                                                                                                                                                                                                            |
| Desktop input            | [useMirrorInput](../src/useMirrorInput.ts) handles focus, layout, physical keys, pointer events and scroll timing. [Controls](../src/Controls.tsx) keeps unsaved settings local to the current connection.                                                                                                                                                                                                                                                                                                |
| Consent and device state | The [Windows worker](../src-tauri/src/controller.rs) owns the receiver, Bluetooth peripheral and active input session. It publishes the video handle and status together. [Approval](../src-tauri/src/approval.rs) matches both the AirPlay sender and paired Bluetooth device for each profile. Only one device can control a session.                                                                                                                                                                   |
| Control decisions        | [Policy](../src-tauri/src/policy.rs) decides which requests need focus or stop the agent, when control can start or change, and whether a session continues, pauses or stops. [Link](../src-tauri/src/link.rs) decides what a change of the Bluetooth link means for a session. Both are library modules without Windows calls and are tested on every platform.                                                                                                                                          |
| Input delivery           | The [queue](../src-tauri/src/inbox.rs) accepts Esc and Disconnect even when busy and merges adjacent moves. [Input checks](../src-tauri/src/safety.rs) cancel manual gestures on focus loss and both input sources on layout or consent changes. [Bluetooth](../src-tauri/src/bluetooth.rs) checks the paired subscriber again before sending. Only releases can be retried.                                                                                                                              |
| Capture                  | [Recording](../src/recording.ts) encodes the mirror canvas. [Rust](../src-tauri/src/capture.rs) chooses the destination and checks recording IDs before writing. The [window handler](../src-tauri/src/recording.rs) asks the encoder to stop and defers close until the final write finishes. [Loopback](../src-tauri/src/loopback.rs) captures the receiver's audio and [PCM](../src-tauri/src/pcm.rs) buffers at most 250 ms of it. [recordAudio](../src/recordAudio.ts) places it on the audio clock. |
| Preferences on disk      | [Storage](../src-tauri/src/storage.rs) replaces `control.json` and `window.json` in one step, so an interrupted write keeps the previous contents.                                                                                                                                                                                                                                                                                                                                                        |
| Local transfers          | A separate [TLS service](../src-tauri/src/transfer) accepts one item at a time. The [desktop adapter](../src-tauri/src/transfers) handles files and clipboard data. The [panel](../src/Transfers.tsx) receives metadata and consent prompts. MCP has no transfer tools. See the [transfer protocol](transfer-protocol.md).                                                                                                                                                                                |
| Agent access             | The [stdio server](../src-tauri/src/mcp.rs) sends typed calls over a [local Windows named pipe](../src-tauri/src/pipe.rs). Both peers check the executable path. The desktop owns [approval](../src-tauri/src/agent_session.rs), requests frames from the mirror canvas and runs [gestures](../src-tauri/src/automation.rs) through the same Bluetooth worker as manual input.                                                                                                                            |

## Worker and queue

Keep blocking Windows operations outside the snapshot lock. A queued command has been accepted for processing. Read the next session status to confirm its effect.

- **Capacity:** The queue holds 12 requests besides moves. A press, release, key or wheel step that does not fit revokes control, because losing it would change the gesture.
- **Moves:** A move replaces the last queued request if that is also a move from the same focus period, consent and picture. Moves never pass or merge across another request. They do not count toward the 12 requests and never revoke control.
- **Pointer entry:** Edge samples do use queue space. With Pointer entry on, a click during a long agent action can therefore be rejected and end control.
- **Relative motion:** Pointer mode splits a long move into reports of at most 127 counts per axis. One move sends at most eight reports, so a release does not wait behind a long burst. The next move picks up the remainder.

The worker waits up to 3 seconds per Bluetooth setup or discovery operation and 200 ms per input notification. A notification timeout stops new presses and allows up to 200 ms total for neutral reports before retiring the link. Windows cancellation is best effort. A report already submitted may still arrive, and synchronous driver calls can still block.

## Recording audio

The video skips whatever a WebView stall delays, so the audio does the same. The Rust buffer drops its oldest frames past 250 ms. The WebView schedules at most 120 ms ahead of the audio clock and trims the oldest frames past that. The clock keeps running, so skipped audio becomes silence.

Audio capture gives up if nothing reads it for 10 seconds. The recording fails if the audio clock itself stands still for about 5 seconds of incoming audio.

## Receiver process

The [Windows patch](../packaging/windows/uxplay.patch) for UxPlay:

- reads a random per-launch PIN from a private stdin pipe and limits failed attempts
- accepts playback gain on that pipe
- checks for parent exit
- supplies the sender key and framed H.264 to Nearside through a private output pipe

Receiver logs are discarded. The PIN stays out of command arguments and files.

## Input timing and origins

**Touch (Zoom tap).** The HID descriptor adapts [IceScreenTouch](https://github.com/shinplaster/IceScreenTouch/blob/7d30b0f4ee1bbde677146929659a29b0752cac09/docs/ARCHITECTURE.md) by Shin-plaster ([notice](../THIRD-PARTY-NOTICES.txt)). The touch sequence follows [TouchPlayer](https://github.com/shinplaster/IceScreenTouch/blob/7d30b0f4ee1bbde677146929659a29b0752cac09/src/IceScreenTouch.Core/TouchPlayer.cs) and [TouchGestureEngine](https://github.com/shinplaster/IceScreenTouch/blob/7d30b0f4ee1bbde677146929659a29b0752cac09/src/IceScreenTouch.Core/TouchGestureEngine.cs). It uses contact 0, lifts at the final position and clears all contacts. Normal taps have a 70 ms minimum hold and 25 ms minimum gap. Cancellation releases immediately. The [iOS 27 hardware report](https://github.com/onehumanbeing/esp32-iphone-agent/issues/277) used different hardware. Zoom acceptance can change with iOS.

**Precise and Pointer.** Precise adapts the [absolute mouse report](https://github.com/xhoantran/iphone-use/blob/bc0fe36e78ec5a3af095c813574e3a8b7bbea4dd/Sources/iPhoneUse/HIDReportMap.swift) and [click timing](https://github.com/xhoantran/iphone-use/blob/bc0fe36e78ec5a3af095c813574e3a8b7bbea4dd/Sources/iPhoneUse/Input.swift) from iPhone Use by NewWave AI ([MIT notice](../THIRD-PARTY-NOTICES.txt)). Precise waits 60 ms after positioning. Both pointer modes hold a click for at least 80 ms unless interrupted. Each mode releases its own button and retries a failed release once.

**Battery Service.** Nearside publishes the [Bluetooth HID profile's Battery Service](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/hogp_v1-2_1777405843/HOGP_v1.2/out/en/index-en.html) where supported. Its fixed 100% represents the externally powered virtual accessory. Nearside reads neither device's battery. If Windows blocks the Battery Service, Nearside still attempts HID alone.
