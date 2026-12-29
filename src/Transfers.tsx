import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Clipboard,
  FileUp,
  LockKeyhole,
  Smartphone,
  ArrowDownToLine,
  QrCode,
  X,
} from "lucide-react";

type Item = {
  kind: "text" | "png" | "file";
  size: number;
  name: string | null;
};
type View =
  | { state: "pair"; qr: string; seconds: number }
  | { state: "confirm"; id: number; code: string }
  | { state: "ready"; connected: boolean; message: string | null }
  | { state: "offering"; item: Item; seconds: number; connected: boolean }
  | { state: "incoming"; id: number; item: Item }
  | {
      state: "progress";
      id: number;
      sent: number;
      total: number;
      receiving: boolean;
    }
  | { state: "stopped"; reason: string }
  | { state: "busy" | "expired" };
type Setup = {
  addresses: string[];
  paired: boolean;
  shared: string | null;
  listening: boolean;
};
type Snapshot = {
  verified: boolean;
  view: View;
  dropped: string | null;
  dropError: boolean;
};
type Action =
  | { type: "shared"; address: string | null }
  | { type: "open"; address: string }
  | { type: "cancelFile"; id: number }
  | { type: "answer"; id: number; allow: boolean }
  | {
      type:
        | "clipboard"
        | "file"
        | "sendDrop"
        | "clearDrop"
        | "cancel"
        | "forget"
        | "close";
    };

function Details({ item }: { item: Item }) {
  const size =
    item.size >= 1048576
      ? (item.size / 1048576).toFixed(1) + " MiB"
      : Math.ceil(item.size / 1024) + " KiB";
  return (
    <div className="transfer-card">
      <strong>
        <bdi>
          {item.name ??
            (item.kind === "png" ? "Clipboard image" : "Clipboard text")}
        </bdi>
      </strong>
      <p>{size}</p>
    </div>
  );
}

const preference = "nearside.transfers.address";

function preferredAddress(addresses: string[]) {
  try {
    const saved = localStorage.getItem(preference);
    if (saved && addresses.includes(saved)) return saved;
  } catch {
    // WebView storage can be disabled.
  }
  return addresses[0] ?? "";
}

function rememberAddress(address: string | null) {
  try {
    if (address) localStorage.setItem(preference, address);
    else localStorage.removeItem(preference);
  } catch {
    // The active network remains the default without storage.
  }
}

const apply = (action: Action) => invoke<void>("transfer_action", { action });

export function Transfers({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [setup, setSetup] = useState<Setup>({
    addresses: [],
    paired: false,
    shared: null,
    listening: false,
  });
  const [address, setAddress] = useState("");
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const updateSnapshot = useCallback((next: Snapshot | null) => {
    setSnapshot(next);
    if (next?.verified)
      setSetup((prev) => (prev.paired ? prev : { ...prev, paired: true }));
  }, []);
  const [error, setError] = useState("");
  const [pending, setPending] = useState<Action["type"] | null>(null);
  const [forget, setForget] = useState(false);
  const active = snapshot !== null;
  const view = snapshot?.view;

  useEffect(() => {
    if (snapshot?.verified) rememberAddress(address);
  }, [address, snapshot?.verified]);

  useEffect(() => {
    dialog.current?.showModal();
    void invoke<Setup>("transfer_setup")
      .then((next) => {
        setSetup(next);
        setAddress(
          next.shared && next.addresses.includes(next.shared)
            ? next.shared
            : preferredAddress(next.addresses),
        );
        if (!next.addresses.length)
          setError("Join a private IPv4 network and reopen Transfers.");
      })
      .catch((e) => setError(String(e)));
    return () => {
      void apply({ type: "close" });
    };
  }, []);

  useEffect(() => {
    if (!active || pending) return;
    let cancelled = false;
    let timer: number;
    async function refresh() {
      try {
        const next = await invoke<Snapshot | null>("transfer_status");
        if (cancelled) return;
        updateSnapshot(next);
        if (!next) {
          setForget(false);
          setError("Transfers stopped. Start again when ready.");
          return;
        }
        timer = window.setTimeout(refresh, 250);
      } catch (e) {
        if (!cancelled) {
          setError(String(e));
          setSnapshot(null);
          void apply({ type: "close" });
        }
      }
    }
    timer = window.setTimeout(refresh, 250);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [active, pending, updateSnapshot]);

  async function perform(action: Action) {
    if (pending) return;
    setError("");
    setPending(action.type);
    setForget(false);
    try {
      // Returning users can choose the item in the same click that starts sharing.
      if (!active && (action.type === "clipboard" || action.type === "file")) {
        await apply({ type: "open", address });
        const started = await invoke<Snapshot | null>("transfer_status");
        updateSnapshot(started);
        if (started?.view.state !== "ready" || !dialog.current?.open) return;
      }
      await apply(action);
      if (action.type === "shared") {
        setSetup((prev) => ({
          ...prev,
          shared: action.address,
          listening: !!action.address,
        }));
        return;
      }
      if (action.type === "forget") {
        rememberAddress(null);
        setSetup((prev) => ({
          ...prev,
          paired: false,
          shared: null,
          listening: false,
        }));
      }
      const next = await invoke<Snapshot | null>("transfer_status");
      updateSnapshot(next);
    } catch (e) {
      setError(String(e));
    } finally {
      setPending(null);
    }
  }
  const run = (action: Action) => void perform(action);
  const sendActions = (
    <div className="transfer-actions">
      <button
        className="primary"
        disabled={!address}
        onClick={() => run({ type: "clipboard" })}
      >
        <Clipboard /> Send clipboard
      </button>
      <button disabled={!address} onClick={() => run({ type: "file" })}>
        <FileUp /> Choose a file
      </button>
    </div>
  );

  return (
    <dialog
      ref={dialog}
      onClose={onClose}
      aria-label="Transfers"
      className="transfers"
    >
      <div className="help">
        <div className="size-title">
          <strong>Transfers</strong>
          <button
            className="icon"
            aria-label="Close transfers"
            onClick={() => dialog.current?.close()}
          >
            <X />
          </button>
        </div>
        <fieldset disabled={pending !== null}>
          {!view ? (
            <>
              {setup.paired ? (
                <>
                  <h2>Send to your device</h2>
                  {sendActions}
                  <button
                    disabled={!address}
                    onClick={() => run({ type: "open", address })}
                  >
                    <ArrowDownToLine /> Receive from device
                  </button>
                  <p>
                    Close this panel or minimize Nearside to stop manual
                    transfers.
                  </p>
                </>
              ) : (
                <>
                  <div className="transfer-intro">
                    <QrCode />
                    <strong>Pair your iPhone or iPad</strong>
                    <p>
                      Open Nearside on your device on the same private network.
                    </p>
                  </div>
                  <button
                    className="primary"
                    disabled={!address}
                    onClick={() => run({ type: "open", address })}
                  >
                    Start transfers
                  </button>
                </>
              )}
              <details className="transfer-settings">
                <summary>Connection · {address || "No address"}</summary>
                <label>
                  PC address
                  <select
                    value={address}
                    onChange={(event) => setAddress(event.target.value)}
                  >
                    {setup.addresses.map((ip) => (
                      <option key={ip}>{ip}</option>
                    ))}
                  </select>
                </label>
                <p>
                  Choose the PC’s Wi-Fi or Ethernet address. Allow private
                  network access if Windows asks.
                </p>
                {setup.paired &&
                  (forget ? (
                    <>
                      <p>
                        Remove this pairing? Forget the PC on your device before
                        pairing again.
                      </p>
                      <button onClick={() => setForget(false)}>
                        Keep pairing
                      </button>
                      <button onClick={() => run({ type: "forget" })}>
                        Remove pairing
                      </button>
                    </>
                  ) : (
                    <button className="quiet" onClick={() => setForget(true)}>
                      Forget phone
                    </button>
                  ))}
              </details>
            </>
          ) : view.state === "expired" || view.state === "stopped" ? (
            <>
              <p>
                {view.state === "stopped"
                  ? view.reason
                  : "The pairing code expired or the connection closed."}
              </p>
              <button onClick={() => run({ type: "close" })}>
                Back to setup
              </button>
            </>
          ) : view.state === "pair" ? (
            <>
              <h2>Scan with Nearside on your device</h2>
              <img
                className="pair-qr"
                src={view.qr}
                alt="Private pairing code"
              />
              <p>Tap Scan pairing code. Keep this code private.</p>
              <p className="transfer-clock">Code expires in {view.seconds}s</p>
            </>
          ) : view.state === "confirm" || view.state === "incoming" ? (
            <>
              {view.state === "confirm" ? (
                <>
                  <h2>Do both codes match?</h2>
                  <strong className="transfer-code">{view.code}</strong>
                  <p>
                    Compare these digits with the ones on your device before
                    pairing.
                  </p>
                </>
              ) : (
                <>
                  <h2>Accept from your paired device?</h2>
                  <Details item={view.item} />
                  <p>
                    {view.item.kind === "file"
                      ? "Save in Downloads → Nearside."
                      : "This replaces your Windows clipboard."}
                  </p>
                </>
              )}
              <button
                onClick={() =>
                  run({ type: "answer", id: view.id, allow: false })
                }
              >
                Decline
              </button>
              <button
                className="primary"
                onClick={() =>
                  run({ type: "answer", id: view.id, allow: true })
                }
              >
                {view.state === "confirm"
                  ? "Codes match · Pair"
                  : view.item.kind === "file"
                    ? "Save file"
                    : "Copy to clipboard"}
              </button>
            </>
          ) : view.state === "offering" ? (
            <>
              <h2>
                {view.connected
                  ? "Ready on your device"
                  : "Waiting for your device"}
              </h2>
              <Details item={view.item} />
              <p>
                {view.connected
                  ? view.item.kind === "file"
                    ? "Tap Save or share on your device."
                    : "Tap Copy to clipboard on your device."
                  : "Open Nearside on your device. On older versions, tap Receive from PC."}
              </p>
              <p className="transfer-clock">Expires in {view.seconds}s</p>
              <button onClick={() => run({ type: "cancel" })}>
                Cancel offer
              </button>
            </>
          ) : view.state === "ready" ? (
            <>
              <div className="transfer-peer" role="status">
                <Smartphone />
                <div>
                  <strong>
                    {view.connected ? "Device connected" : "Ready to share"}
                  </strong>
                  <p>
                    {pending === "file" || pending === "sendDrop"
                      ? "Preparing file…"
                      : (view.message ??
                        (view.connected
                          ? "Choose an item or send from your device."
                          : "Open Nearside on your paired device."))}
                  </p>
                </div>
              </div>
              {snapshot.dropped ? (
                <>
                  <h2>Send this file?</h2>
                  <div className="transfer-card">
                    <bdi>{snapshot.dropped}</bdi>
                  </div>
                  <button
                    className="primary"
                    onClick={() => run({ type: "sendDrop" })}
                  >
                    Send file
                  </button>
                  <button onClick={() => run({ type: "clearDrop" })}>
                    Cancel
                  </button>
                </>
              ) : (
                <>
                  {sendActions}
                  <p className="transfer-card">
                    {snapshot.dropError
                      ? "Drop just one file at a time."
                      : "Or drop a file here"}
                  </p>
                </>
              )}
            </>
          ) : view.state === "progress" ? (
            <>
              <h2>
                {view.receiving ? "Receiving file" : "Sending file"} ·{" "}
                {Math.floor((view.sent * 100) / view.total)}%
              </h2>
              <progress
                aria-label="File transfer"
                value={view.sent}
                max={view.total}
              />
              <button onClick={() => run({ type: "cancelFile", id: view.id })}>
                Cancel transfer
              </button>
            </>
          ) : (
            <p role="status">Finishing…</p>
          )}
          {setup.paired && (!view || view.state === "ready") && (
            <details className="transfer-settings">
              <summary>
                Shared clipboard ·{" "}
                {setup.shared ? (setup.listening ? "On" : "Paused") : "Off"}
              </summary>
              <p>
                Your paired device can read and replace clipboard text and
                images, including passwords, without approval while Nearside
                runs. Sharing pauses when Windows locks or leaves the Private
                network.
              </p>
              {setup.shared ? (
                <>
                  <p>
                    {setup.listening
                      ? "Listening"
                      : "Waiting for a private connection"}{" "}
                    on {setup.shared}. Files still require approval.
                  </p>
                  <p>
                    In iPhone Shortcuts, use Get Windows Text → Copy to
                    Clipboard, or Get Clipboard → Send Text to Windows. Assign
                    each shortcut to Back Tap.
                  </p>
                  <button
                    onClick={() => run({ type: "shared", address: null })}
                  >
                    Turn off shared clipboard
                  </button>
                </>
              ) : (
                <button
                  disabled={!address}
                  onClick={() => run({ type: "shared", address })}
                >
                  Enable shared clipboard on {address || "this network"}
                </button>
              )}
            </details>
          )}
          {(view?.state === "ready" || view?.state === "pair") && (
            <button
              className="quiet transfer-address"
              onClick={() => run({ type: "close" })}
            >
              <LockKeyhole />
              {address} · Change connection
            </button>
          )}
          {error && (
            <p className="error" role="alert">
              {error}
            </p>
          )}
        </fieldset>
      </div>
    </dialog>
  );
}
