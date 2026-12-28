import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Clipboard, FileUp, LockKeyhole, X } from "lucide-react";

type Item = {
  kind: "text" | "png" | "file";
  size: number;
  name: string | null;
};
type View =
  | { state: "pair"; qr: string }
  | { state: "confirm"; id: number; code: string }
  | { state: "ready"; message: string | null }
  | { state: "offering"; item: Item }
  | { state: "incoming"; id: number; item: Item }
  | {
      state: "progress";
      id: number;
      sent: number;
      total: number;
      receiving: boolean;
    }
  | { state: "busy" | "expired" };
type Snapshot = { view: View; dropped: string | null; dropError: boolean };
type Action =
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

const apply = (action: Action) => invoke<void>("transfer_action", { action });

export function Transfers({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [addresses, setAddresses] = useState<string[]>([]);
  const [address, setAddress] = useState("");
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [error, setError] = useState("");
  const [pending, setPending] = useState(false);
  const [forget, setForget] = useState(false);
  const active = snapshot !== null;
  const view = snapshot?.view;

  useEffect(() => {
    dialog.current?.showModal();
    void invoke<string[]>("transfer_addresses")
      .then((ips) => {
        setAddresses(ips);
        setAddress(ips[0] ?? "");
        if (!ips.length)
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
        setSnapshot(next);
        if (!next) {
          setForget(false);
          setError("Transfers stopped. Start again when ready.");
          return;
        }
        timer = window.setTimeout(refresh, 450);
      } catch (e) {
        if (!cancelled) {
          setError(String(e));
          setSnapshot(null);
          void apply({ type: "close" });
        }
      }
    }
    timer = window.setTimeout(refresh, 450);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [active, pending]);

  async function run(action: Action) {
    if (pending) return;
    setError("");
    setPending(true);
    setForget(false);
    try {
      await apply(action);
      setSnapshot(await invoke<Snapshot | null>("transfer_status"));
    } catch (e) {
      setError(String(e));
    } finally {
      setPending(false);
    }
  }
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
        <fieldset disabled={pending}>
          {!view ? (
            <>
              <h2>Share with your iPhone or iPad</h2>
              <p>
                Open the Nearside companion on the same trusted network. No
                mirroring needed.
              </p>
              <label>
                PC address
                <select
                  value={address}
                  onChange={(event) => setAddress(event.target.value)}
                >
                  {addresses.map((ip) => (
                    <option key={ip}>{ip}</option>
                  ))}
                </select>
              </label>
              <button
                className="primary"
                disabled={!address}
                onClick={() => run({ type: "open", address })}
              >
                Start transfers
              </button>
              <p>
                Allow private network access if Windows asks. Closing this panel
                or minimizing Nearside stops sharing.
              </p>
            </>
          ) : view.state === "expired" ? (
            <>
              <p>The pairing code expired or the connection closed.</p>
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
              <p>
                Use Scan pairing code within 90 seconds. Keep this code private.
              </p>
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
                {view.state === "confirm" ? "Codes match · Pair" : "Accept"}
              </button>
            </>
          ) : view.state === "offering" ? (
            <>
              <h2>Ready to collect</h2>
              <Details item={view.item} />
              <p>
                Tap Receive from PC in Nearside on your device within 90
                seconds.
              </p>
              <button onClick={() => run({ type: "cancel" })}>
                Cancel offer
              </button>
            </>
          ) : view.state === "ready" ? (
            <>
              {view.message && <p role="status">{view.message}</p>}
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
                  <button
                    className="primary"
                    onClick={() => run({ type: "clipboard" })}
                  >
                    <Clipboard /> Send clipboard
                  </button>
                  <button onClick={() => run({ type: "file" })}>
                    <FileUp /> Choose a file
                  </button>
                  <p className="transfer-card">
                    {snapshot.dropError
                      ? "Drop just one file at a time."
                      : "Or drop a file here"}
                  </p>
                  <p>
                    To receive an item, send it from your device and approve it
                    here.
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
          {active && (
            <p className="privacy">
              <LockKeyhole />
              Local connection · {address}
            </p>
          )}
          {error && (
            <p className="error" role="alert">
              {error}
            </p>
          )}
          {(view?.state === "ready" || !view) &&
            (forget ? (
              <>
                <p>
                  Remove this pairing? You’ll need to forget the PC on your
                  device and pair again.
                </p>
                <button onClick={() => setForget(false)}>Keep pairing</button>
                <button onClick={() => run({ type: "forget" })}>
                  Remove pairing
                </button>
              </>
            ) : (
              <button className="quiet" onClick={() => setForget(true)}>
                Forget phone
              </button>
            ))}
        </fieldset>
      </div>
    </dialog>
  );
}
