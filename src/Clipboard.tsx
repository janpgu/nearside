import { useEffect, useEffectEvent, useRef, useState } from "react";
import { ArrowDownToLine, ArrowUpFromLine, Clipboard, X } from "lucide-react";
import {
  clipboard,
  type ClipboardAction,
  type ClipboardInfo,
  type Input,
  type PasteKey,
} from "./bridge";

interface Props {
  token: number;
  paused: boolean;
  keyboard: boolean;
  consumer: boolean;
  pointer: boolean;
  pause: () => void;
  restoreFocus: () => void;
  input: (event: Input) => void;
}

export function ClipboardPanel({
  token,
  paused,
  keyboard,
  consumer,
  pointer,
  pause,
  restoreFocus,
  input,
}: Props) {
  const panel = useRef<HTMLDialogElement>(null);
  const [info, setInfo] = useState<ClipboardInfo>();
  const [visible, setVisible] = useState(false);
  const [setup, setSetup] = useState(false);
  const [pasteMethod, setPasteMethod] = useState<PasteKey | "command">(
    "command",
  );
  const [selected, setSelected] = useState("");
  const [busy, setBusy] = useState<ClipboardAction["type"]>();
  const [problem, setProblem] = useState("");
  const [assignment, setAssignment] =
    useState<Extract<ClipboardAction, { type: "assign" }>>();
  const [notice, setNotice] = useState("");
  const address = selected || info?.paired || info?.addresses[0] || "";
  const pending = busy === "send" || busy === "receive";

  useEffect(() => {
    if (!notice) return;
    const timer = setTimeout(() => setNotice(""), 5500);
    return () => clearTimeout(timer);
  }, [notice]);

  function open() {
    if (!panel.current?.open) {
      pause();
      panel.current?.showModal();
      setVisible(true);
    }
  }

  async function run(action: ClipboardAction) {
    if (busy || paused) return;
    const { type } = action;
    setBusy(type);
    setAssignment(type === "assign" ? action : undefined);
    setProblem("");
    setNotice("");
    if (type === "inspect") setInfo(undefined);
    if (type === "send" || type === "receive") panel.current?.close();
    try {
      const current = await clipboard(token, action);
      setInfo(current);
      if (type === "pair" || type === "confirm")
        panel.current?.scrollTo?.(0, 0);
      if (type === "inspect") {
        setSelected("");
        setSetup(false);
      }
      if (type === "confirm") setSetup(true);
      if (type === "send")
        setNotice("Sent to Shortcuts. Paste on iPhone when ready.");
      if (type === "receive") setNotice("Copied to Windows.");
    } catch (e) {
      setProblem(String(e));
    } finally {
      setBusy(undefined);
    }
  }

  const hotkey = useEffectEvent((event: KeyboardEvent) => {
    if (
      paused ||
      !event.ctrlKey ||
      event.metaKey ||
      event.altKey ||
      event.isComposing ||
      !(event.target instanceof HTMLElement) ||
      event.target.getAttribute("role") !== "application" ||
      document.querySelector("dialog[open]") ||
      !["KeyC", "KeyV"].includes(event.code)
    )
      return;
    event.preventDefault();
    if (event.repeat || busy) return;
    const paste = event.code === "KeyV";
    if (event.shiftKey) void run({ type: paste ? "send" : "receive" });
    else if (paste && pasteMethod !== "command") {
      if (pasteMethod === "keyboard" ? keyboard : consumer)
        input({ type: "pasteKey", key: pasteMethod });
      else
        setNotice(
          "Selected Paste key unavailable. Choose another method in Universal Clipboard.",
        );
    } else if (keyboard) input({ type: "edit", paste });
  });
  useEffect(() => {
    const key = (e: KeyboardEvent) => hotkey(e);
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);

  const close = () => {
    if (busy === "pair") pause();
    setProblem("");
    setAssignment(undefined);
    panel.current?.close();
  };
  return (
    <>
      <button
        className="icon"
        aria-label="Universal Clipboard"
        title="Universal Clipboard"
        disabled={paused || !!busy}
        onClick={() => {
          open();
          void run({ type: "inspect" });
        }}
      >
        <Clipboard />
      </button>
      <dialog
        className="clipboard"
        aria-label="Universal Clipboard"
        ref={panel}
        onClose={() => {
          setVisible(false);
          setAssignment(undefined);
          restoreFocus();
        }}
      >
        <div className="size-title">
          <strong>Universal Clipboard</strong>
          <button className="icon" aria-label="Close clipboard" onClick={close}>
            <X />
          </button>
        </div>
        {busy === "inspect" ? (
          <p>Checking this PC…</p>
        ) : (
          info &&
          (info.paired ? (
            <>
              <p>
                One item at a time, while Nearside has focus. Copy on the source
                device first.
              </p>
              <div className="transfer-actions">
                <button
                  disabled={!!busy || paused}
                  onClick={() => void run({ type: "send" })}
                >
                  <ArrowUpFromLine />
                  Send to iPhone <kbd>Ctrl+Shift+V</kbd>
                </button>
                <button
                  disabled={!!busy || paused}
                  onClick={() => void run({ type: "receive" })}
                >
                  <ArrowDownToLine />
                  Get from iPhone <kbd>Ctrl+Shift+C</kbd>
                </button>
              </div>
              <p>
                {info.trigger === "buttons"
                  ? "Shortcuts use AssistiveTouch buttons."
                  : info.trigger === "keyboard"
                    ? "Shortcuts use Full Keyboard Access."
                    : "Run the matching Shortcut on your iPhone within 45 seconds."}{" "}
                Ctrl+C and Ctrl+V copy and paste on the phone.
              </p>
              <label>
                Ctrl+V method
                <select
                  value={pasteMethod}
                  disabled={!!busy || paused}
                  onChange={(event) => {
                    const value = event.target.value;
                    if (
                      value === "command" ||
                      value === "keyboard" ||
                      value === "consumer"
                    ) {
                      setPasteMethod(value);
                    }
                  }}
                >
                  <option value="command" disabled={!keyboard}>
                    Command + V (default)
                  </option>
                  <option value="keyboard" disabled={!keyboard}>
                    Keyboard Paste
                  </option>
                  <option value="consumer" disabled={!consumer}>
                    Consumer Paste
                  </option>
                </select>
              </label>
              <p>
                If iOS asks for permission, try a different method for this
                session. Some apps may ignore dedicated Paste keys. You can also
                use Paste in the iPhone text menu.
              </p>
              <details
                open={setup}
                onToggle={(e) => setSetup(e.currentTarget.open)}
              >
                <summary>Finish Shortcuts setup</summary>
                <Recipes />
              </details>
              {(["buttons", "keyboard"] as const).map((trigger) => {
                const buttons = trigger === "buttons";
                const available = buttons ? pointer : keyboard;
                const enabled = info.trigger === trigger;
                const labels = buttons
                  ? ["Button 2", "Button 3"]
                  : ["Ctrl+Shift+8", "Ctrl+Shift+9"];
                return (
                  <details key={trigger}>
                    <summary>
                      {buttons
                        ? "AssistiveTouch buttons"
                        : "Keyboard automation"}
                      {enabled && " · On"}
                    </summary>
                    {buttons ? (
                      <p>
                        Turn on AssistiveTouch and leave Full Keyboard Access
                        off. On iPhone, open AssistiveTouch → Devices → your PC
                        → Customize Additional Buttons. Only while iPhone waits
                        for a button, click below. Choose the matching Shortcut
                        on iPhone. Repeat for the other button. Leave Button 1
                        alone.
                      </p>
                    ) : (
                      <p>
                        Full Keyboard Access can take over Space and arrow keys.
                        Under Settings → Accessibility → Keyboards &amp; Typing
                        → Full Keyboard Access → Commands, select a Shortcut.
                        While iPhone waits for keys, click its matching button
                        here.
                      </p>
                    )}
                    <div className="assign">
                      {[false, true].map((receive) => (
                        <button
                          key={String(receive)}
                          disabled={!!busy || paused || !available}
                          onClick={() =>
                            void run({ type: "assign", trigger, receive })
                          }
                        >
                          {receive ? "To PC" : "From PC"} ·{" "}
                          {labels[receive ? 1 : 0]}
                        </button>
                      ))}
                    </div>
                    {paused ? (
                      <p role="status">Input paused. Keep Nearside in focus.</p>
                    ) : (
                      assignment?.trigger === trigger && (
                        <p
                          role={problem ? "alert" : "status"}
                          className={problem ? "error" : undefined}
                        >
                          {problem ||
                            (busy === "assign"
                              ? "Sending over Bluetooth…"
                              : `${labels[assignment.receive ? 1 : 0]} sent over Bluetooth. Check the iPhone for a list of actions.`)}
                        </p>
                      )
                    )}
                    {!available && (
                      <p>
                        {buttons ? "Mouse" : "Keyboard"} unavailable over
                        Bluetooth.
                      </p>
                    )}
                    <label className="clip-check">
                      <input
                        type="checkbox"
                        checked={enabled}
                        disabled={!!busy || paused || (!available && !enabled)}
                        onChange={(e) =>
                          void run({
                            type: "automate",
                            trigger: e.target.checked ? trigger : null,
                          })
                        }
                      />
                      {buttons ? "Use assigned buttons" : "Use assigned keys"}
                    </label>
                  </details>
                );
              })}
              <details>
                <summary>PC address · {info.paired}</summary>
                <Host host={info.host} />
                <button
                  className="quiet"
                  disabled={!!busy}
                  onClick={() => void run({ type: "forget" })}
                >
                  Forget clipboard pairing
                </button>
              </details>
            </>
          ) : info.candidate ? (
            <>
              <h2>Verify your iPhone</h2>
              <p>
                In the Shortcut, tap SSH Key. Compare the phone’s SHA256 hash
                with this one.
              </p>
              <code>{info.candidate}</code>
              <p>
                Only approve an exact match. This authorizes this key for future
                transfers you start.
              </p>
              <button
                disabled={!!busy || paused}
                className="primary"
                onClick={() =>
                  void run({ type: "confirm", phone: info.candidate! })
                }
              >
                Hashes match · Pair
              </button>
              <button className="quiet" onClick={close}>
                Cancel
              </button>
            </>
          ) : (
            <>
              <p>
                Use Apple Shortcuts on a trusted network. Keep Nearside focused.
              </p>
              <label>
                PC address
                <select
                  disabled={!!busy}
                  value={address}
                  onChange={(e) => setSelected(e.target.value)}
                >
                  {info.addresses.map((ip) => (
                    <option key={ip}>{ip}</option>
                  ))}
                </select>
              </label>
              {!info.addresses.length && (
                <p className="error">
                  No private network found. Connect to Wi-Fi or Ethernet and
                  reopen this panel.
                </p>
              )}
              <p>
                On iPhone, create <b>From PC</b> with <b>Run Script Over SSH</b>
                . Enter the PC address above.
              </p>
              <dl>
                <dt>Port</dt>
                <dd>48371</dd>
                <dt>User</dt>
                <dd>nearside</dd>
                <dt>Authentication</dt>
                <dd>SSH Key · Ed25519</dd>
                <dt>Script</dt>
                <dd>get</dd>
              </dl>
              <button
                className="primary"
                disabled={!address || !!busy || paused}
                onClick={() => void run({ type: "pair", address })}
              >
                {busy === "pair" ? "Waiting for iPhone…" : "Start pairing"}
              </button>
              <p>
                Run From PC within 90 seconds. Verify the PC key first. Pairing
                sends only a sample.
              </p>
              <Host host={info.host} />
            </>
          ))
        )}
        {problem && !assignment && (
          <p role="alert" className="error">
            {problem}
          </p>
        )}
      </dialog>
      {!visible && (pending || problem || notice) && (
        <div className="clip-notice" role="status">
          <span>
            {pending
              ? `Waiting for ${busy === "send" ? "From PC" : "To PC"} on iPhone…`
              : problem || notice}
          </span>
          <button
            className="icon"
            aria-label={
              pending ? "Cancel transfer" : "Dismiss clipboard message"
            }
            onClick={() => {
              if (pending) pause();
              setProblem("");
              setNotice("");
              restoreFocus();
            }}
          >
            <X />
          </button>
        </div>
      )}
    </>
  );
}

function Host({ host }: { host: string }) {
  return (
    <div>
      <p>PC host key</p>
      <code>{host}</code>
    </div>
  );
}

function Recipes() {
  return (
    <>
      <p>
        <b>From PC</b> · After the get action, Base64 Decode the result, Get
        Text from Input, then Copy to Clipboard. Turn on Local Only.
      </p>
      <p>
        For images, check whether the original SSH result begins with{" "}
        <b>iVBORw0KGgo</b>. If so, use Get Images from Input on the decoded data
        instead of Get Text. Copy the If Result.
      </p>
      <p>
        <b>To PC</b> · Start a second Shortcut with Get Clipboard → Base64
        Encode. Copy the SSH action from From PC. Use the same key, set Script
        to <b>put</b> and Input to the encoded result.
      </p>
    </>
  );
}
