# MCP server (experimental)

Nearside includes a local [MCP](https://modelcontextprotocol.io/) server. It lets an assistant on the same PC see the mirror and, if you allow it, operate the phone.

> [!WARNING]
> Only approve clients you trust. Screenshots can include notifications and private content, and your client may send them to its AI provider. With control approved, the assistant can act without asking again.

## Connect

1. Add a **stdio** server named `nearside` to your MCP client. Use the full path to `Nearside.exe` as the command, usually `C:\Users\<you>\AppData\Local\Programs\Nearside\Nearside.exe`, with the argument `--mcp`.
2. Open Nearside, connect your iPhone and enable control if the assistant should use it.
3. Choose **Mirror tools → Start MCP** and ask the assistant to call `get_status` within 90 seconds.
4. Compare the code it reports with the one in Nearside. Then allow viewing only, or viewing and control, for 10 to 120 minutes.

## During a session

- The assistant can work while you use other windows. Keep the mirror open.
- You can move the mouse over the mirror. Clicks and keys wait until the current action ends.
- **Stop MCP** shows recent actions, without typed text.
- **Click through** is not available during a session.

Clicking or typing a lot during a long action can end control, as can a single click while [Pointer entry](user-guide.md#pointer-entry-experimental) is on.

## End a session

| Action                                                      | Effect                                  |
| ----------------------------------------------------------- | --------------------------------------- |
| **Stop MCP**                                                | Ends the session, your control stays on |
| <kbd>Esc</kbd> in Nearside                                  | Ends the session and your control       |
| Disconnecting, minimizing to the tray or closing the client | Ends the session                        |

Setup stops the MCP server when you update Nearside. If your client starts it again, disable the server there and choose **Retry**.

## Tools

| Tool                     | Description                                                                                                |
| ------------------------ | ---------------------------------------------------------------------------------------------------------- |
| `get_status`             | Returns the verification code before approval, then the display size, `revision` and available controls    |
| `screenshot`             | Returns the current picture as JPEG with its `revision`                                                    |
| `tap`, `swipe`           | Use pixel coordinates from the latest screenshot and its `revision`. Need **Precise** or **Zoom tap**      |
| `press_key`, `type_text` | Send a key such as `KeyZ` or `ArrowLeft`, or up to 128 printable ASCII characters for a US keyboard layout |
| `home`, `app_switcher`   | Go to the Home Screen or open the App Switcher                                                             |

Take a new screenshot after each action to check the result, and after rotating or folding the phone. Bluetooth cannot confirm that iOS acted on an input.
