import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ChevronLeft, ChevronRight, Activity } from "lucide-react";
import type { Status } from "./bridge";

const guideKey = "nearside.guide.completed";
const steps = [
  [
    "Get connected",
    "Use the same trusted network on both devices. Ethernet on your PC and Wi-Fi on your iPhone work together.",
  ],
  [
    "Share your screen",
    "Choose Connect iPhone on the welcome screen. On your iPhone, open Control Center → Screen Mirroring → Nearside. Enter the code if asked.",
  ],
  [
    "Add control if you like",
    "Pair the PC in iPhone Bluetooth settings. Turn on AssistiveTouch under Accessibility → Touch, then choose Set up control in Nearside.",
  ],
];

function complete() {
  try {
    return localStorage.getItem(guideKey) === "yes";
  } catch {
    return false;
  }
}

export function Guide({ replay = false }: { replay?: boolean }) {
  const [step, setStep] = useState(() => (replay || complete() ? -1 : 0));
  function finish() {
    setStep(-1);
    try {
      localStorage.setItem(guideKey, "yes");
    } catch {
      /* The guide remains dismissible without storage. */
    }
  }
  if (step < 0)
    return replay ? (
      <button onClick={() => setStep(0)}>Replay setup guide</button>
    ) : (
      <p>See your screen here and use your mouse and keyboard to control it.</p>
    );
  return (
    <section className="guide" aria-label="Setup guide">
      <div aria-live="polite">
        <strong>
          <span>{step + 1} / 3</span>
          {steps[step][0]}
        </strong>
        <p>{steps[step][1]}</p>
      </div>
      <div className="guide-nav">
        {step < 2 && (
          <button className="quiet" onClick={finish}>
            Skip guide
          </button>
        )}
        {step > 0 && (
          <button
            className="quiet"
            aria-label="Previous step"
            onClick={() => setStep(step - 1)}
          >
            <ChevronLeft />
          </button>
        )}
        <button
          className="quiet"
          onClick={() => (step === 2 ? finish() : setStep(step + 1))}
        >
          {step === 2 ? "Done" : "Next"}
          <ChevronRight />
        </button>
      </div>
    </section>
  );
}

type Checks = { network: boolean | null; bluetooth: string | null };
export function Diagnostics({ status }: { status: Status }) {
  const [result, setResult] = useState<Checks>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  async function check() {
    setError("");
    setBusy(true);
    try {
      setResult(await invoke<Checks>("check_connection"));
    } catch (e) {
      setResult(undefined);
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <div className="diagnostics">
      <button onClick={() => void check()} disabled={busy}>
        <Activity />
        {busy
          ? "Checking this PC…"
          : result
            ? "Check again"
            : "Check connection"}
      </button>
      {error && <p role="alert">{error}</p>}
      {result && (
        <div role="status">
          <strong>Network</strong>
          <p>
            {result.network === null
              ? "Windows couldn’t check network connectivity."
              : result.network
                ? "Windows reports a network connection."
                : "Connect your PC to the same network as your iPhone."}
          </p>
          <strong>AirPlay</strong>
          <p>
            {status.attached
              ? "Video received."
              : status.stream !== null
                ? "Receiver running. Only your phone can confirm discovery. Check the private network firewall prompt for UxPlay and avoid guest Wi-Fi."
                : "Receiver stopped. Choose Connect iPhone to start it."}
          </p>
          <strong>Bluetooth control</strong>
          <p>
            {result.bluetooth ||
              "Bluetooth LE peripheral mode supported and radio on."}
          </p>
          {status.connection && <p>{status.connection}</p>}
          {status.bluetooth && !status.available.some(Boolean) && (
            <p>
              Check your desktop’s Wi-Fi/Bluetooth antenna. If the PC appears
              twice, verify both pairing requests.
            </p>
          )}
          {result.bluetooth && <p>You can still mirror without control.</p>}
        </div>
      )}
    </div>
  );
}

export function ConnectionSetting({
  name,
  label,
}: {
  name: "notifications" | "recovery";
  label: string;
}) {
  const [enabled, setEnabled] = useState<boolean>();
  const [problem, setProblem] = useState("");
  useEffect(() => {
    void invoke<boolean>(name + "_enabled")
      .then(setEnabled)
      .catch((e) => setProblem(String(e)));
  }, [name]);
  return (
    <>
      <label>
        <input
          type="checkbox"
          checked={enabled ?? false}
          disabled={enabled === undefined}
          onChange={async (event) => {
            const next = event.target.checked;
            try {
              await invoke("set_" + name, { enabled: next });
              setEnabled(next);
              setProblem("");
            } catch (e) {
              setProblem(String(e));
            }
          }}
        />
        {label}
      </label>
      {problem && <p role="alert">{problem}</p>}
    </>
  );
}
