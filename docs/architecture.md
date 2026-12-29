# Architecture

Nearside is a [Tauri 2](https://v2.tauri.app/) app with a Rust backend and a React frontend. It connects three independent channels:

```mermaid
flowchart LR
  phone[iPhone] -- AirPlay --> uxplay[UxPlay process]
  uxplay -- H.264 over a private pipe --> rust[Rust backend]
  rust -- frames --> webview[WebView2]
  webview -- input --> rust
  rust -- Bluetooth HID --> phone
  companion[Companion app] <-- TLS 1.3 --> rust
```

UxPlay receives the mirror and plays its audio through GStreamer. WebView2 decodes the video with WebCodecs and draws it to a canvas. The Rust backend owns all devices, windows and files. The frontend cannot choose file paths or start processes.

Code without Windows calls lives in library modules, so most of the logic is tested on every platform.

## Components

| Area          | Code                                                                                                                                      | Responsibility                                                         |
| ------------- | ----------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| Worker        | [controller.rs](../src-tauri/src/controller.rs)                                                                                           | Owns the receiver, the Bluetooth service and the input session         |
| Decisions     | [policy.rs](../src-tauri/src/policy.rs), [link.rs](../src-tauri/src/link.rs)                                                              | When control may start, continue, pause or stop                        |
| Receiver      | [listener.rs](../src-tauri/src/listener.rs), [recovery.rs](../src-tauri/src/recovery.rs)                                                  | Process lifetime, reconnection and network changes                     |
| Approvals     | [approval.rs](../src-tauri/src/approval.rs)                                                                                               | Matches the AirPlay sender and the Bluetooth device to a saved profile |
| Input queue   | [inbox.rs](../src-tauri/src/inbox.rs), [safety.rs](../src-tauri/src/safety.rs)                                                            | Accepts, merges and invalidates requests                               |
| Bluetooth     | [bluetooth.rs](../src-tauri/src/bluetooth.rs), [descriptor.rs](../src-tauri/src/descriptor.rs), [reports.rs](../src-tauri/src/reports.rs) | HID service, descriptors and reports                                   |
| Capture       | [capture.rs](../src-tauri/src/capture.rs), [loopback.rs](../src-tauri/src/loopback.rs), [recording.ts](../src/recording.ts)               | Screenshots, video encoding and mirror audio                           |
| Transfers     | [transfer](../src-tauri/src/transfer), [transfers](../src-tauri/src/transfers)                                                            | [Protocol](transfer-protocol.md) server, and its files and clipboard   |
| MCP           | [mcp.rs](../src-tauri/src/mcp.rs), [pipe.rs](../src-tauri/src/pipe.rs), [agent_session.rs](../src-tauri/src/agent_session.rs)             | Stdio server, connection to the running app and approval               |
| Connection UI | [useConnection.ts](../src/useConnection.ts), [Setup.tsx](../src/Setup.tsx)                                                                | Status, video decoding and setup guide                                 |
| Input UI      | [useMirrorInput.ts](../src/useMirrorInput.ts), [Controls.tsx](../src/Controls.tsx)                                                        | Pointer, keyboard and scroll events                                    |
| Companion     | [ios/Nearside](../ios/Nearside)                                                                                                           | SwiftUI app for transfers                                              |

## Input

All input, manual or from MCP, goes through one queue to the worker, which sends it over Bluetooth.

- **Consent:** Every request carries a token for the current approval, focus period and picture. Requests with an outdated token are discarded.
- **Queue:** The queue holds 12 requests. Consecutive moves are merged and do not count. If a click, key or wheel step does not fit, control stops, so no release can get lost. **Esc** and **Disconnect** are always accepted.
- **Subscriber:** Before each report, the worker checks that exactly the approved device is subscribed.
- **Timeouts:** A notification may take up to 200 ms. After a timeout, only releases are sent before the link is closed.
- **Drag release:** The mirror sends the release position if it differs from the last position sent. Pointer mode splits moves into reports of up to 127 counts per axis, eight reports per move. On normal release it can start additional reports for 250 ms, then discards any remaining motion so it cannot affect hover. A pause or cancellation skips this step.

Touch input holds a tap for at least 70 ms and pauses 25 ms between taps. Precise waits 60 ms after moving and holds a click for at least 80 ms. The touch descriptor and sequence are adapted from [IceScreenTouch](https://github.com/shinplaster/IceScreenTouch/blob/7d30b0f4ee1bbde677146929659a29b0752cac09/docs/ARCHITECTURE.md), and the absolute mouse report and click timing from [iPhone Use](https://github.com/xhoantran/iphone-use/tree/bc0fe36e78ec5a3af095c813574e3a8b7bbea4dd).

The Bluetooth service includes the Battery Service required by the [HID over GATT profile](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/hogp_v1-2_1777405843/HOGP_v1.2/out/en/index-en.html) and always reports 100%.

## Recording

The canvas is recorded with MediaRecorder. Audio comes from the receiver process through Windows process loopback and is scheduled up to 120 ms ahead on the audio clock. If the WebView stalls, late audio is dropped and becomes silence, which keeps sound and picture in sync.

The window stays open until the last chunk is written.

## Receiver process

A [patch](../packaging/windows/uxplay.patch) adapts UxPlay to run as a child process. It:

- reads the PIN and volume from a private pipe and limits failed attempts
- sends the sender's key and the video to Nearside through a second pipe
- exits together with Nearside

The PIN never appears in command arguments, files or logs.

## Files

Settings are written to a temporary file that then replaces the original, so an interrupted write keeps the previous contents.
