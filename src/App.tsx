import {
  useEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type PointerEvent,
} from "react";
import {
  Airplay,
  AppWindow,
  Bluetooth,
  Check,
  ChevronDown,
  CircleStop,
  House,
  Keyboard,
  Layers,
  Link2,
  Monitor,
  MousePointer2,
  Play,
  Smartphone,
  Unlink,
} from "lucide-react";
import logo from "../assets/icon.svg";
import {
  area,
  getStatus,
  launch,
  point,
  request,
  type Input,
  type Request,
  type Settings,
  type Status,
} from "./bridge";
import "./style.css";

const empty: Status = {
  attached: false,
  bluetooth: false,
  connection: "",
  available: [false, false, false, false],
  ticket: 0,
  token: null,
  error: null,
};

export function App() {
  const [status, setStatus] = useState(empty);
  const [settings, setSettings] = useState<Settings>({
    orientation: "portrait",
    ratio: "full",
    pointer: false,
  });
  const [error, setError] = useState("");
  const [pending, setPending] = useState(false);
  const stage = useRef<HTMLDivElement>(null);
  const lastMove = useRef(0);
  const lastScroll = useRef(-Infinity);
  const armed = status.token !== null;
  const [mouse, touch, consumer, keyboard] = status.available;
  const ready = settings.pointer ? mouse : touch;
  const canEnable = ready && status.attached && !pending;

  function send(command: Request) {
    if (command.type !== "input" && command.type !== "layout") setError("");
    if (command.type === "bluetooth") setPending(true);
    void request(command).catch((e: unknown) => {
      setPending(false);
      setError(String(e));
    });
  }
  function input(input: Input) {
    if (status.token !== null)
      send({ type: "input", token: status.token, input });
  }

  useEffect(() => {
    let active = true;
    let timer: number;
    async function refresh() {
      try {
        const next = await getStatus();
        if (active) {
          setStatus(next);
          if (next.bluetooth !== status.bluetooth || next.error)
            setPending(false);
        }
      } catch (e) {
        if (active) setError(String(e));
      }
      if (active) timer = window.setTimeout(refresh, 180);
    }
    void refresh();
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [status.bluetooth]);

  useEffect(() => {
    const el = stage.current!;
    const update = () => {
      if (document.visibilityState === "visible")
        send({ type: "layout", area: area(el) });
    };
    const observer = new ResizeObserver(update);
    observer.observe(el);
    const disable = () => send({ type: "disable" });
    window.addEventListener("blur", disable);
    window.addEventListener("pagehide", disable);
    window.addEventListener("resize", update);
    return () => {
      observer.disconnect();
      window.removeEventListener("blur", disable);
      window.removeEventListener("pagehide", disable);
      window.removeEventListener("resize", update);
    };
  }, []);

  useEffect(() => {
    if (status.token === null) return;
    stage.current?.focus({ preventScroll: true });
    const escape = (event: globalThis.KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        send({ type: "disable" });
      }
    };
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, [status.token]);

  function key(event: KeyboardEvent) {
    if (
      !armed ||
      !keyboard ||
      event.ctrlKey ||
      event.metaKey ||
      event.altKey ||
      event.nativeEvent.isComposing ||
      ["Escape", "Tab", "Shift"].includes(event.key)
    )
      return;
    event.preventDefault();
    input({ type: "key", code: event.code, shift: event.shiftKey });
  }

  function down(event: PointerEvent<HTMLDivElement>) {
    if (!armed || !event.isPrimary || event.button !== 0) return;
    event.currentTarget.focus();
    event.currentTarget.setPointerCapture(event.pointerId);
    input({ type: "down", point: point(event) });
  }
  function move(event: PointerEvent<HTMLDivElement>) {
    if (
      !armed ||
      !event.isPrimary ||
      (!settings.pointer && !(event.buttons & 1))
    )
      return;
    if (event.timeStamp - lastMove.current < 16) return;
    lastMove.current = event.timeStamp;
    input({ type: "move", point: point(event) });
  }

  function attach() {
    send(
      status.attached
        ? { type: "detach" }
        : { type: "attach", area: area(stage.current!) },
    );
  }
  const guidance = armed
    ? (settings.pointer
        ? "Click at the iPhone pointer."
        : "Click, hold or drag in the mirror.") + " Esc stops input."
    : !status.attached
      ? "Attach a live video window to begin."
      : !status.bluetooth
        ? "Start Bluetooth to pair your iPhone."
        : !ready
          ? "Waiting for the " +
            (settings.pointer ? "mouse" : "touch") +
            " subscription."
          : "Confirm this is the mirrored phone before enabling input.";
  const problem = error || status.error;

  return (
    <main onContextMenu={(e) => e.preventDefault()}>
      <header>
        <img src={logo} width={28} height={28} alt="" />
        <strong>Nearside</strong>
        <span className={"badge" + (status.attached ? " live" : "")}>
          <i />
          {status.attached ? "Mirroring" : "Standby"}
        </span>
        <button className="subtle" disabled={armed} onClick={attach}>
          {status.attached ? <Unlink /> : <Link2 />}
          {status.attached ? "Detach" : "Attach UxPlay"}
        </button>
      </header>
      <div
        className={"stage" + (armed ? " armed" : "")}
        ref={stage}
        role="application"
        aria-label="iPhone mirror"
        tabIndex={armed ? 0 : -1}
        onKeyDown={key}
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={(e) => {
          if (e.isPrimary && e.button === 0) input({ type: "up" });
        }}
        onPointerCancel={() => send({ type: "disable" })}
        onLostPointerCapture={() => input({ type: "up" })}
        onPointerLeave={() => input({ type: "leave" })}
        onWheel={(e) => {
          if (
            !armed ||
            e.ctrlKey ||
            !e.deltaY ||
            e.timeStamp - lastScroll.current < (settings.pointer ? 40 : 170)
          )
            return;
          lastScroll.current = e.timeStamp;
          input({ type: "wheel", point: point(e), down: e.deltaY > 0 });
        }}
      >
        {!status.attached && (
          <section className="setup">
            <div className="diagram" aria-hidden="true">
              <Monitor />
              <span>
                <Airplay />
              </span>
              <Smartphone />
            </div>
            <h1>Mirror your iPhone</h1>
            <p>Connect both devices to the same network.</p>
            <ol>
              <li>
                <span>1</span>Start UxPlay and keep its PIN window open.
              </li>
              <li>
                <span>2</span>On iPhone, choose Screen Mirroring → Nearside.
              </li>
              <li>
                <span>3</span>Click Attach UxPlay when the video appears.
              </li>
            </ol>
            <button
              className="primary"
              onClick={() => {
                setError("");
                void launch().catch((e) => setError(String(e)));
              }}
            >
              <Play />
              Start UxPlay…
            </button>
          </section>
        )}
      </div>
      <div className="toolbar">
        {armed ? (
          <>
            <button
              className="subtle"
              disabled={!consumer}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => input({ type: "home", twice: false })}
            >
              <House />
              Home
            </button>
            <button
              className="subtle"
              disabled={!consumer}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => input({ type: "home", twice: true })}
            >
              <Layers />
              App switcher
            </button>
            <span className="keys">
              <Keyboard />
              {keyboard ? "Keyboard on" : "Keyboard off"}
            </span>
          </>
        ) : (
          <>
            <label>
              <Smartphone />
              <select
                aria-label="Orientation"
                value={settings.orientation}
                onChange={(e) =>
                  setSettings({
                    ...settings,
                    orientation: e.target.value as Settings["orientation"],
                  })
                }
              >
                <option value="portrait">Portrait</option>
                <option value="topLeft">Top left</option>
                <option value="topRight">Top right</option>
                <option value="upsideDown">Upside down</option>
              </select>
              <ChevronDown />
            </label>
            <label>
              <AppWindow />
              <select
                aria-label="Picture ratio"
                value={settings.ratio}
                onChange={(e) =>
                  setSettings({
                    ...settings,
                    ratio: e.target.value as Settings["ratio"],
                  })
                }
              >
                <option value="full">Full frame</option>
                <option value="wide">11 × 16</option>
                <option value="tall">9 × 19.5</option>
                <option value="classic">9 × 16</option>
              </select>
              <ChevronDown />
            </label>
            <label>
              <MousePointer2 />
              <select
                aria-label="Input mode"
                value={settings.pointer ? "pointer" : "touch"}
                onChange={(e) =>
                  setSettings({
                    ...settings,
                    pointer: e.target.value === "pointer",
                  })
                }
              >
                <option value="touch">Zoom tap</option>
                <option value="pointer">Pointer</option>
              </select>
              <ChevronDown />
            </label>
          </>
        )}
      </div>
      <footer>
        <div className="messages" role="status">
          <div className={ready ? "paired" : ""}>
            {ready ? <Check /> : <Bluetooth />}
            <span>
              {pending
                ? "Updating Bluetooth…"
                : status.connection || "Bluetooth is off"}
            </span>
          </div>
          <p className={problem ? "error" : ""} title={problem || guidance}>
            {problem || guidance}
          </p>
        </div>
        <div className="actions">
          <button
            disabled={pending}
            onClick={() =>
              send({ type: "bluetooth", start: !status.bluetooth })
            }
          >
            <Bluetooth />
            {status.bluetooth ? "Stop" : "Start"} Bluetooth
          </button>
          {armed ? (
            <button className="stop" onClick={() => send({ type: "disable" })}>
              <CircleStop />
              Disable input <kbd>Esc</kbd>
            </button>
          ) : (
            <button
              className="primary"
              disabled={!canEnable}
              onClick={() =>
                send({ type: "enable", ticket: status.ticket, settings })
              }
            >
              <MousePointer2 />
              Enable input
            </button>
          )}
        </div>
      </footer>
    </main>
  );
}
