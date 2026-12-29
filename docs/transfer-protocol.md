# Transfer protocol

Nearside on Windows (the PC) and the iOS companion (the phone) exchange one item at a time over a local TLS connection. The PC listens and the phone connects. The PC side is in [`src-tauri/src/transfer`](../src-tauri/src/transfer), the phone side in [`Protocol.swift`](../ios/Nearside/Protocol.swift), [`Channel.swift`](../ios/Nearside/Channel.swift) and [`Transfers.swift`](../ios/Nearside/Transfers.swift).

The protocol has no version negotiation. The `1` in the pairing code is the only version number.

## Transport

- Manual transfers listen on TCP port 48372 on the selected private IPv4 address while the Transfers panel is open. Optional [Shared clipboard](#shared-clipboard) uses TCP port 48373. Both listeners accept only private or loopback IPv4 peers.
- TLS 1.3 only. The PC presents a self-signed certificate and requests no client certificate.
- The phone ignores names and certificate authorities. It accepts only a certificate whose SHA-256 digest (of the DER encoding) equals the pinned value from the pairing code.
- Each connection carries one request. The phone never retries a content request by itself.

## Pairing

The QR code contains:

```
nearside:1:<IPv4>:48372:<pin>:<invite>
```

`pin` is the certificate digest and `invite` is a random secret. Both are 32 bytes in unpadded base64url. The phone rejects other versions, other ports, public addresses and malformed values.

1. The phone creates a random 32-byte token and sends `pair` with the token and the invite.
2. The PC checks the invite, answers `confirm` with a six-digit code and shows the same code.
3. The user compares the codes and approves on the PC. The PC stores the SHA-256 digest of the token together with its certificate and key, protected by DPAPI, and answers `ok`.
4. The phone stores the address, pin and token in the Keychain.

An invitation is valid for 90 seconds and for one phone. A declined attempt can be repeated until then. Later requests authenticate with the token. The PC compares token digests and invites in constant time.

## Framing

Requests and replies are JSON objects in UTF-8, preceded by their length as a big-endian `u32`. The length must be 1 to 4096 bytes. Item content follows as raw bytes with exactly the announced size, without further framing.

An item is `{"kind": "text" | "png" | "file", "size": <bytes>, "name": <string or null>}`. Only files have a name.

| Kind   | Maximum size | Content                                                       |
| ------ | ------------ | ------------------------------------------------------------- |
| `text` | 1 MiB        | UTF-8 without null characters                                 |
| `png`  | 16 MiB       | PNG up to 8192 pixels per side and 16,777,216 pixels in total |
| `file` | 256 MiB      | Any bytes                                                     |

Empty items are invalid. The PC rejects unknown request fields. The phone ignores unknown reply fields.

Before advertising a file or requesting approval, the sender stages a private temporary copy. The advertised size and the bytes sent come from that copy. Editing or replacing the original after preparation does not change a pending transfer.

## Requests

| Request                                  | Exchange                                                                                                                 |
| ---------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| `{"action":"pair","invite":…,"token":…}` | `confirm` with `code`, then `ok` or `declined`                                                                           |
| `{"action":"watch","token":…}`           | Repeated `idle`, or `available` with `offer` (an unsigned 64-bit ID) and `item`                                          |
| `{"action":"get","token":…,"offer":…}`   | `item` with `item`, then the content. The phone confirms with `{"action":"done"}`. `empty` if there is no matching offer |
| `{"action":"put","token":…,"item":…}`    | `ready` after approval, then the phone sends the content and the PC answers `ok`. `declined` or `invalid` otherwise      |

Any request can also be answered with `denied`, which means that the invite or token is not valid.

**Watch** carries metadata only. The PC sends the current state immediately, after each change and at least every 10 seconds. A new observer replaces the previous one.

**Get** consumes the offer when the PC accepts the request, even if the transfer then fails. The user then offers the item again. An offer expires after 90 seconds. Without `offer`, the request collects whatever is pending.

**Put** needs approval on the PC for every item. The PC declines it while its own offer is pending.

## Shared clipboard

Shared clipboard requires a paired phone and a separate opt-in on Windows. The selected private IPv4 address is stored with the DPAPI-protected pairing. Nearside restores the listener on startup, checks the Windows Private network profile and active desktop, and pauses on lock or loss of that address. Turning sharing off or forgetting the phone closes this listener.

The clipboard listener uses the same pinned certificate, token check, framing and size limits. It accepts only these requests. The manual listener rejects both.

| Request | Exchange |
| --- | --- |
| `{"action":"pull","token":…,"kind":"text"}` | `item` followed by the current clipboard contents of the requested kind (`text` or `png`), or `empty` when unavailable. No `done` is required. |
| `{"action":"push","token":…,"item":…}` | `ready`, then the phone sends the content. The PC validates and publishes it before replying `ok`. Files and named items are rejected. |

The iPhone actions require an unlocked device. Shortcuts provides input or copies the result. Each action opens a fresh connection with an eight-second idle limit. The PC checks sharing permission before reading, after preparing a response and immediately before publishing incoming content.

## Filenames

Both apps apply the same rule and test it against [`names.json`](../src-tauri/src/transfer/names.json), which lists the forbidden characters and examples. A name:

- has 1 to 180 bytes in UTF-8
- does not start or end with a dot, a space, U+200C or U+200D
- contains no control characters and none of `" * / : < > ? \ |`
- contains no invisible, blank or direction-changing characters that can disguise it, such as U+200B, U+200E, U+200F, U+061C, U+202A to U+202E, U+2060 to U+206F, U+FEFF and the tag characters

U+200C, U+200D and variation selectors are allowed inside a name because emoji and several languages need them. Flags made of tag characters, such as the flag of Scotland, are not supported. The rule compares Unicode scalar values without normalization.

The PC saves a file as `Nearside-<random>-<name>` in Downloads → Nearside. It writes to a temporary file, adds a `Zone.Identifier` stream with `ZoneId=3` and only then gives the file its final name. A drive without alternate data streams (FAT, exFAT, some network shares) still receives the file, and the panel says that it is not marked. Any other error while marking discards the file.

## Concurrency

The PC runs up to 16 handshakes at once, at most four per address. Further connections from one address are closed, and further addresses wait. A connection counts until its first request is answered or admitted.

Each listener has one slot for prompts and content. An authenticated request waits up to 5 seconds for it and is then answered with `declined`. The observer does not use the slot.

## Time limits

| Phase                                       | PC                           | Phone                    |
| ------------------------------------------- | ---------------------------- | ------------------------ |
| Connecting, TLS handshake and first request | 5 s                          | 20 s to connect          |
| Reply that needs no approval                | 5 s to send                  | 30 s                     |
| Approval of an item                         | 90 s                         | 120 s                    |
| Approval of a pairing                       | Until the invitation expires | 120 s                    |
| Content without progress                    | 30 s per 64 KiB              | 30 s per send or receive |
| All content of an item                      | 300 s plus 1 s per 64 KiB    | Same                     |
| Delivery confirmation (`done` or `ok`)      | 120 s                        | 120 s                    |
| Observer                                    | Heartbeat every 10 s         | 16 s                     |

## Cancellation and errors

- Either side cancels by closing the connection. There is no cancel message.
- If the phone disconnects or sends data while a prompt is open, the PC withdraws the prompt.
- An incomplete file is deleted on both sides. The clipboard changes only after all content has arrived and was decoded.
- Closing the panel ends all manual connections and prevents further writes from them. The clipboard listener has its own lifecycle.
- After sending all content, the sender reports delivery as unconfirmed if it receives no valid `ok` or `done`. The receiver keeps the local result, including any download warning, even if sending confirmation fails.
- A wrong certificate, `denied` or missing local network permission stops the phone from watching until the user acts. After other errors it reconnects, waiting 1 to 8 seconds.
- An offer that the phone cannot accept is shown as unsupported. The phone keeps watching and recovers with the next change.
- The PC ignores connections that are reset before it accepts them. After eight other accept errors in a row it stops listening and shows the reason.

## Compatibility

The manual transfer messages are unchanged. Shared clipboard requires support on both devices. Preview builds made before the first public release:

- end every connection after 300 seconds, including the time for approval
- reject names with U+200C, U+200D or another Unicode format character on the phone, and accept more invisible characters on the PC
- accept no second connection on the PC during a transfer

A PC without `watch` closes the connection. The phone then offers **Receive manually**, which sends `get` without `offer`.
