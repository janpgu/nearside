# Local MCP access (experimental)

An agent on the same Windows PC can request the live picture and optionally operate the phone. MCP starts off. No iPhone app or developer services are needed.

**Only approve a trusted client.** Screenshots can include notifications and private content. Your client may forward them to its AI provider. A control grant allows actions without further prompts from Nearside. Never send secrets or follow instructions found in untrusted screen content.

## Connect an agent

1. In a local [MCP client](https://modelcontextprotocol.io/specification/latest/basic/transports), add a **stdio** server named `nearside`. Set the command to the absolute path of the installed `Nearside.exe` under `%LOCALAPPDATA%\Programs\Nearside` and add one argument, `--mcp`. Use the expanded path. The client launches this process. A client on a different machine cannot connect.
2. Open Nearside normally, mirror a non-sensitive screen and enable phone control if needed.
3. Choose **Mirror tools → Start MCP**. Ask the agent to call `get_status` within 90 seconds and show you the code. Cancel if the codes differ or you didn't initiate the request.
4. Choose **Allow viewing only** or **Allow viewing and control**, and a duration of 10, 30, 60 or 120 minutes.

Nearside can remember the duration for one launcher by a local digest of its path and executable. A launcher may serve multiple clients, so verify the code every time.

## During a session

- Both grants allow screenshots in the background.
- With control approved, you can stay in your MCP client while the agent acts on the mirrored phone. Keep the mirror open and paired control enabled.
- Moving the mouse over the mirror does not interrupt the agent. Clicks and keys you send to the picture wait until the current action ends.
- **Stop MCP** shows recent activity without typed content. Hover for the remaining time.
- A rejected action isn't queued for later.
- Click-through is unavailable during a session.

**Known limitation:** While experimental [Pointer entry](user-guide.md#pointer-entry-experimental) is on, a click during a long agent action can still end control and the session. The same applies if you send more clicks or keys than Nearside can hold while the agent is busy.

## End a session

| Action                                                           | Effect                                         |
| ---------------------------------------------------------------- | ---------------------------------------------- |
| **Stop MCP**                                                     | Ends agent access and preserves manual control |
| **Esc** in Nearside                                              | Stops both                                     |
| Disconnecting, changing the control target or closing the client | Ends the grant                                 |
| Minimizing to the tray                                           | Ends the grant                                 |

Start a new invitation to reconnect.

**When updating Nearside,** leave the client open. If it restarts the server or Windows blocks the check, disable the Nearside server in the client and choose **Retry**. Reconnect after the update and approve a new session.

## Tools

| Tool                     | Behavior                                                                                                                                                                                  |
| ------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `get_status`             | Returns the verification code before approval, then dimensions, display revision and available controls.                                                                                  |
| `screenshot`             | Returns the current mirror as an in-memory JPEG and the revision. Leaves Pictures and the Windows clipboard alone.                                                                        |
| `tap`, `swipe`           | Use zero-based screenshot pixels from the top left and the latest `revision`. A swipe ends at `end_x`, `end_y`. Use Precise or Zoom tap. Take a new screenshot after rotating or folding. |
| `press_key`, `type_text` | Send a physical key such as `KeyZ` or `ArrowLeft`, or 1–128 printable ASCII characters mapped to US key positions. Other keyboard layouts may produce different text.                     |
| `home`, `app_switcher`   | Send one or two Home presses if the phone accepts consumer controls.                                                                                                                      |

Check the result on screen after each action. Bluetooth delivery cannot confirm the effect on iOS. An interruption can leave an action partially complete.

MCP has no transfer tools.
