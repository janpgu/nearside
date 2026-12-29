import { useRef, useState } from "react";
import {
  Bluetooth,
  Check,
  ChevronRight,
  House,
  Keyboard,
  KeyboardOff,
  Layers,
  RotateCw,
  SlidersHorizontal,
  X,
} from "lucide-react";
import type { Input, Request, Settings, Status } from "./bridge";

const modes = { precise: "Precise", touch: "Zoom tap", pointer: "Pointer" };
const angles = {
  portrait: "0°",
  topLeft: "90°",
  upsideDown: "180°",
  topRight: "270°",
};
const tops = {
  portrait: "Portrait",
  topLeft: "Top left",
  topRight: "Top right",
  upsideDown: "Upside down",
};

interface Props {
  status: Status;
  settings: Settings;
  pending: boolean;
  problem: string;
  paused: boolean;
  send: (command: Request) => void;
  input: (event: Input) => void;
  restoreFocus: () => void;
}

export function Controls({
  status,
  settings,
  pending,
  problem,
  paused,
  send,
  input,
  restoreFocus,
}: Props) {
  const panel = useRef<HTMLDialogElement>(null);
  const [editing, setEditing] = useState(false);
  const [selection, setSelection] = useState<{
    ticket: number;
    value: Settings;
  }>();
  const draft =
    selection?.ticket === status.ticket ? selection.value : settings;
  const change = (patch: Partial<Settings>) =>
    setSelection({ ticket: status.ticket, value: { ...draft, ...patch } });
  const armed = status.token !== null;
  const [pointer, touch, consumer, keyboard, precise] = status.available;
  const supported = { pointer, touch, precise };
  const canSubmit =
    status.attached &&
    !status.layoutPending &&
    status.bluetooth &&
    supported[draft.mode] &&
    !pending;
  const first = !status.savedSettings && !armed;
  const needsSetup = first || (!armed && !supported[settings.mode]);
  const action = armed
    ? "Apply changes"
    : first
      ? "Allow & remember"
      : "Enable input";
  const issue =
    problem ||
    (draft.mode === "precise" && pointer && !precise
      ? "Precise unavailable. Re-pair Bluetooth once."
      : "");
  const setup =
    draft.mode === "touch"
      ? "Turn on Zoom in Settings → Accessibility and keep magnification at 1×."
      : "On iPhone, turn on Settings → Accessibility → Touch → AssistiveTouch.";
  function open(advanced: boolean) {
    send({ type: "pause" });
    setSelection(undefined);
    setEditing(advanced);
    panel.current?.showModal();
  }
  function apply() {
    if (!canSubmit) return;
    if (status.token !== null) {
      send({
        type: "configure",
        ticket: status.ticket,
        token: status.token,
        settings: draft,
      });
    } else {
      send({ type: "enable", ticket: status.ticket, settings: draft });
    }
    panel.current?.close();
  }
  function bluetooth() {
    send({ type: "bluetooth", start: !status.bluetooth });
  }

  return (
    <>
      <footer>
        {armed ? (
          <>
            <button
              className="icon"
              title="Home"
              aria-label="Home"
              disabled={!consumer || paused}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => input({ type: "home", twice: false })}
            >
              <House />
            </button>
            <button
              className="icon"
              title="App switcher"
              aria-label="App switcher"
              disabled={!consumer || paused}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => input({ type: "home", twice: true })}
            >
              <Layers />
            </button>
            <span
              className="keys"
              title={keyboard ? "Keyboard available" : "Keyboard unavailable"}
            >
              {keyboard ? (
                <Keyboard aria-label="Keyboard on" />
              ) : (
                <KeyboardOff aria-label="Keyboard off" />
              )}
              {modes[settings.mode]}
            </span>
          </>
        ) : (
          <span className="connection" title={status.connection}>
            <Bluetooth />
            {status.connection || "Bluetooth is off"}
          </span>
        )}
        {!status.bluetooth ? (
          <button className="primary" disabled={pending} onClick={bluetooth}>
            Start Bluetooth
          </button>
        ) : needsSetup ? (
          <button className="primary" onClick={() => open(false)}>
            {supported[settings.mode] ? "Set up control" : "Pair iPhone"}
            <ChevronRight />
          </button>
        ) : (
          <button
            className={armed ? "switch" : "primary"}
            role="switch"
            aria-label="iPhone input"
            aria-checked={armed}
            title={armed ? "Disable input (Esc)" : "Enable input"}
            disabled={
              !armed &&
              (!status.attached ||
                status.layoutPending ||
                !supported[settings.mode] ||
                pending)
            }
            onMouseDown={(e) => e.preventDefault()}
            onClick={() =>
              send(
                armed
                  ? { type: "disable" }
                  : { type: "enable", ticket: status.ticket, settings },
              )
            }
          >
            {armed && <i />}
            {armed ? "Control" : "Enable input"}
          </button>
        )}
        <button
          className="icon"
          title="Control settings"
          aria-label="Control settings"
          onClick={() => open(true)}
        >
          <SlidersHorizontal />
        </button>
      </footer>
      <dialog ref={panel} aria-label="Control settings" onClose={restoreFocus}>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            apply();
          }}
        >
          <div className="size-title">
            <strong>{editing ? "Control settings" : "Set up control"}</strong>
            <button
              type="button"
              className="icon"
              aria-label="Close settings"
              onClick={() => panel.current?.close()}
            >
              <X />
            </button>
          </div>
          <div className="device-info">
            {supported[draft.mode] ? <Check /> : <Bluetooth />}
            <span>
              {pending
                ? "Updating Bluetooth…"
                : status.connection || "Bluetooth is off"}
            </span>
          </div>
          {issue && (
            <p role="alert" className="error">
              {issue}
            </p>
          )}
          {!supported[draft.mode] && status.bluetooth && !issue && (
            <p>
              Open Settings → Bluetooth on your iPhone. Choose your PC and
              verify the pairing request.
            </p>
          )}
          {!armed && <p>{setup}</p>}
          {first && (
            <p>
              Confirm this is the mirrored phone. Nearside will remember it and
              resume control on future connections.
            </p>
          )}
          {editing ? (
            <>
              <label>
                Input mode
                <select
                  aria-label="Input mode"
                  value={draft.mode}
                  onChange={(e) => {
                    const mode = e.target.value as Settings["mode"];
                    const wide =
                      status.display &&
                      status.display.width > status.display.height;
                    change({
                      mode,
                      orientation:
                        mode === "touch" && wide ? "topRight" : "portrait",
                    });
                  }}
                >
                  {Object.entries(modes).map(([id, name]) => (
                    <option key={id} value={id}>
                      {name}
                    </option>
                  ))}
                </select>
              </label>
              {armed && draft.mode !== settings.mode && <p>{setup}</p>}
              {draft.mode !== "pointer" && (
                <label>
                  {draft.mode === "precise"
                    ? "Pointer rotation"
                    : "Orientation"}
                  <select
                    aria-label={
                      draft.mode === "precise"
                        ? "Pointer rotation"
                        : "Orientation"
                    }
                    value={draft.orientation}
                    onChange={(e) =>
                      change({
                        orientation: e.target.value as Settings["orientation"],
                      })
                    }
                  >
                    {Object.entries(
                      draft.mode === "precise" ? angles : tops,
                    ).map(([id, name]) => (
                      <option key={id} value={id}>
                        {name}
                      </option>
                    ))}
                  </select>
                </label>
              )}
              <label>
                Picture ratio
                <select
                  aria-label="Picture ratio"
                  value={draft.ratio}
                  onChange={(e) =>
                    change({ ratio: e.target.value as Settings["ratio"] })
                  }
                >
                  <option value="full">Auto</option>
                  <option value="wide">11 × 16</option>
                  <option value="tall">9 × 19.5</option>
                  <option value="classic">9 × 16</option>
                </select>
              </label>
              {draft.mode === "precise" && (
                <label>
                  <input
                    type="checkbox"
                    checked={draft.correctTripleTravel ?? false}
                    onChange={(e) =>
                      change({ correctTripleTravel: e.target.checked })
                    }
                  />
                  Correct 3× pointer travel
                </label>
              )}
              {armed && (
                <p className="shortcut">
                  {draft.mode !== "pointer" && (
                    <>
                      <RotateCw /> Ctrl+R rotates aim.{" "}
                    </>
                  )}
                  Esc stops input.
                </p>
              )}
              {status.savedSettings && (
                <button
                  type="button"
                  className="quiet"
                  onClick={() => {
                    send({ type: "forgetDevice", ticket: status.ticket });
                    panel.current?.close();
                  }}
                >
                  Forget this device
                </button>
              )}
              <button
                type="button"
                className="quiet"
                disabled={pending}
                onClick={bluetooth}
              >
                <Bluetooth />
                {status.bluetooth ? "Stop Bluetooth" : "Start Bluetooth"}
              </button>
            </>
          ) : (
            <button
              type="button"
              className="quiet"
              onClick={() => setEditing(true)}
            >
              <SlidersHorizontal />
              {modes[draft.mode]} · More options
            </button>
          )}
          <button type="submit" className="primary" disabled={!canSubmit}>
            {action}
          </button>
        </form>
      </dialog>
    </>
  );
}
