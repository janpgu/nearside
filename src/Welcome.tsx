import {
  Airplay,
  ArrowRight,
  Bluetooth,
  Copy,
  LoaderCircle,
  LockKeyhole,
  Wifi,
} from "lucide-react";

import { Guide } from "./Setup";
import devices from "../assets/devices.svg";

interface Props {
  standby?: boolean;
  recovering?: boolean;
  help: () => void;
  update: import("react").ReactNode;
  bundled: boolean;
  pin: string | null;
  remembered: boolean;
  starting: boolean;
  problem: string;
  connect: () => void;
}

export function Welcome({
  standby,
  recovering,
  help,
  update,
  bundled,
  pin,
  remembered,
  starting,
  problem,
  connect,
}: Props) {
  return (
    <section className="setup">
      <div className="intro">
        {recovering && !pin ? (
          <>
            <div className="signal">
              <LoaderCircle className="spin" />
            </div>
            <h1>{standby ? "Starting AirPlay…" : "Reconnecting…"}</h1>
            <p>
              Waiting for the local network and receiver. Choose Stop receiver
              to cancel.
            </p>
          </>
        ) : pin ? (
          <>
            <div className="signal">
              <Copy aria-hidden="true" />
            </div>
            <h1>
              {standby
                ? "AirPlay ready"
                : recovering
                  ? "Reconnect your iPhone"
                  : "On your iPhone"}
            </h1>
            <ol className="steps">
              <li>
                Open <b>Control Center</b>.
              </li>
              <li>
                Tap <b>Screen Mirroring</b> <Copy aria-hidden="true" /> and
                choose <b>Nearside</b>.
              </li>
            </ol>
            <div className="code-card">
              <span>AirPlay code</span>
              <output aria-label="AirPlay code">
                {Array.from(pin, (digit, i) => (
                  <span key={i}>{digit}</span>
                ))}
              </output>
              <p>Enter this code if your iPhone asks.</p>
            </div>
            <button className="quiet troubleshoot" onClick={help}>
              Can’t find Nearside?
            </button>
          </>
        ) : (
          <>
            <img className="devices" alt="" src={devices} />
            <h1>Mirror your iPhone</h1>
            {bundled && !remembered ? (
              <Guide />
            ) : (
              <p>
                {bundled
                  ? "See your screen here and use your mouse and keyboard to control it."
                  : "Start UxPlay, then attach the video window."}
              </p>
            )}
            <button
              className="primary connect"
              disabled={starting}
              onClick={connect}
            >
              {starting ? (
                <>
                  <LoaderCircle className="spin" />
                  Connecting…
                </>
              ) : (
                <>
                  <Airplay />
                  {bundled ? "Connect iPhone" : "Start UxPlay…"}
                  <ArrowRight />
                </>
              )}
            </button>
            {bundled && (
              <div className="requirements">
                <span>
                  <Wifi />
                  Same network
                </span>
                <span>
                  <Bluetooth />
                  Bluetooth on
                </span>
              </div>
            )}
          </>
        )}

        {update}
        {problem && (
          <p role="alert" className="error">
            {problem}
          </p>
        )}
      </div>
      {bundled && (
        <div className="privacy">
          <LockKeyhole />
          {pin
            ? "Waiting for your iPhone"
            : remembered
              ? "Control resumes for your approved phone."
              : "You choose whether to allow control."}
        </div>
      )}
    </section>
  );
}
