import { useEffect, useEffectEvent, useRef, useState } from "react";
import { ArrowDownToLine, ArrowUpFromLine, Clipboard, X } from "lucide-react";
import { clipboard, type ClipboardAction, type ClipboardInfo } from "./bridge";

interface Props {
  token: number;
  paused: boolean;
  keyboard: boolean;
  pause: () => void;
  restoreFocus: () => void;
  edit: (paste: boolean) => void;
}

export function ClipboardPanel({
  token,
  paused,
  keyboard,
  pause,
  restoreFocus,
  edit,
}: Props) {
  const panel = useRef<HTMLDialogElement>(null);
  const [info, setInfo] = useState<ClipboardInfo>();
  const [visible, setVisible] = useState(false);
  const [setup, setSetup] = useState(false);
  const [selected, setSelected] = useState("");
  const [busy, setBusy] = useState<ClipboardAction["type"]>();
  const [problem, setProblem] = useState("");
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
    else if (keyboard) edit(paste);
  });
  useEffect(() => {
    const key = (e: KeyboardEvent) => hotkey(e);
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);

  const close = () => {
    if (busy === "pair") pause();
    setProblem("");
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
                {info.automatic
                  ? "Nearside triggers the matching Shortcut."
                  : "Run the matching Shortcut on your iPhone within 45 seconds."}{" "}
                Ctrl+C and Ctrl+V copy and paste on the phone.
              </p>
              <details
                open={setup}
                onToggle={(e) => setSetup(e.currentTarget.open)}
              >
                <summary>Finish Shortcuts setup</summary>
                <Recipes />
              </details>
              <details>
                <summary>Keyboard automation</summary>
                <p>
                  In Settings → Accessibility → Keyboards &amp; Typing → Full
                  Keyboard Access → Commands, select a Shortcut. While iPhone
                  waits for keys, click its matching button here.
                </p>
                <div className="assign">
                  <button
                    disabled={!!busy || paused || !keyboard}
                    onClick={() => void run({ type: "assign", receive: false })}
                  >
                    From PC · Ctrl+Shift+8
                  </button>
                  <button
                    disabled={!!busy || paused || !keyboard}
                    onClick={() => void run({ type: "assign", receive: true })}
                  >
                    To PC · Ctrl+Shift+9
                  </button>
                </div>
                <p>
                  Test Space and arrow keys in Notes. If typing changes, use
                  manual mode and turn Full Keyboard Access off.
                </p>
                <label className="clip-check">
                  <input
                    type="checkbox"
                    checked={info.automatic}
                    disabled={!!busy || (!keyboard && !info.automatic)}
                    onChange={(e) =>
                      void run({ type: "automate", enabled: e.target.checked })
                    }
                  />
                  Trigger Shortcuts over Bluetooth
                </label>
              </details>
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
        {problem && (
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
