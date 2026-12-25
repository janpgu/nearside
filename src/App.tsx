import {
  useCallback,
  useEffect,
  useEffectEvent,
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
  House,
  Keyboard,
  KeyboardOff,
  Layers,
  Link2,
  Monitor,
  MousePointer2,
  Play,
  RotateCw,
  Smartphone,
  Square,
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
import { MirrorSize } from "./MirrorSize";
import { clearSize, duoScreen } from "./sizing";
import { play } from "./video";
import { PreciseWheel } from "./wheel";
import "./style.css";

const modeNames = { touch: "Zoom tap", precise: "Precise", pointer: "Pointer" };
const angles = {
  portrait: "0°",
  topLeft: "90°",
  upsideDown: "180°",
  topRight: "270°",
};

const empty: Status = {
  bundled: true,
  stream: null,
  display: null,
  monitor: null,
  remembered: false,
  activeSettings: null,
  savedSettings: null,
  receiverPin: null,
  attached: false,
  layoutPending: false,
  bluetooth: false,
  connection: "",
  sentMode: null,
  available: [false, false, false, false, false],
  ticket: 0,
  token: null,
  error: null,
};

export function App() {
  const [status, setStatus] = useState(empty);
  const [settings, setSettings] = useState<Settings>({
    orientation: "portrait",
    ratio: "full",
    mode: "touch",
  });
  const [error, setError] = useState("");
  const [pending, setPending] = useState(false);
  const [focused, setFocused] = useState(true);
  const stopVideo = useRef<(() => void) | null>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  const lastTicket = useRef(-1);
  const lastMove = useRef(-Infinity);
  const hoverTimer = useRef<number | undefined>(undefined);
  const lastScroll = useRef(-Infinity);
  const preciseWheel = useRef(new PreciseWheel());
  const simple = status.bundled && !status.attached;
  const armed = status.token !== null;
  const paused = armed && (!focused || status.layoutPending);
  const [mouse, touch, consumer, keyboard, absolute] = status.available;
  const precise = settings.mode === "precise";
  const ready = { touch, pointer: mouse, precise: absolute }[settings.mode];
  const canEnable =
    ready && status.attached && !status.layoutPending && !pending;

  const cancelHover = useCallback(() => {
    window.clearTimeout(hoverTimer.current);
    hoverTimer.current = undefined;
  }, []);
  useEffect(() => {
    const wheel = preciseWheel.current;
    return () => {
      cancelHover();
      wheel.reset();
    };
  }, [
    cancelHover,
    status.token,
    status.display?.revision,
    status.layoutPending,
    settings.mode,
  ]);

  const send = useCallback(
    (command: Request) => {
      if (command.type !== "input" || command.input.type !== "wheel")
        preciseWheel.current.reset();
      if (command.type !== "input" || command.input.type !== "move")
        cancelHover();
      if (
        command.type !== "input" &&
        command.type !== "layout" &&
        command.type !== "pause"
      )
        setError("");
      if (command.type === "stopReceiver") stopVideo.current?.();
      if (command.type === "bluetooth") setPending(true);
      void request(command).catch((e: unknown) => {
        setPending(false);
        setError(String(e));
      });
    },
    [cancelHover],
  );
  function input(input: Input) {
    if (status.token === null || status.layoutPending) return;
    // Activation can deliver pointerdown before React renders the focus event.
    // Windows checks the actual foreground window on every request.
    if (!focused && input.type !== "down" && input.type !== "up") return;
    send({
      type: "input",
      revision: status.display?.revision,
      token: status.token,
      input,
    });
  }

  useEffect(() => {
    let active = true;
    let timer: number;
    async function refresh() {
      try {
        const next = await getStatus();
        if (active) {
          setStatus(next);
          if (next.activeSettings) setSettings(next.activeSettings);
          else if (next.display && next.ticket !== lastTicket.current)
            setSettings(
              next.savedSettings ?? {
                orientation:
                  next.display.width > next.display.height
                    ? "topRight"
                    : "portrait",
                ratio: "full",
                mode: "touch",
              },
            );
          lastTicket.current = next.ticket;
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

  const measure = useEffectEvent(() => {
    const el = stage.current;
    if (el?.parentElement && document.visibilityState === "visible")
      send({
        type: "layout",
        revision: status.display?.revision,
        area: area(el),
        viewport: area(el.parentElement),
      });
  });

  // Re-measure after the live controls mount and retry on subsequent status
  // polls if Windows was still resizing when it received the last bounds.
  useEffect(() => {
    if (status.layoutPending) measure();
  }, [status]);

  useEffect(() => {
    if (!status.attached) return;
    let timer: number;
    const schedule = () => {
      preciseWheel.current.reset();
      window.clearTimeout(timer);
      timer = window.setTimeout(measure, 60);
    };
    const observer = new ResizeObserver(schedule);
    observer.observe(stage.current!);
    window.addEventListener("resize", schedule);
    document.addEventListener("visibilitychange", schedule);
    return () => {
      observer.disconnect();
      window.clearTimeout(timer);
      window.removeEventListener("resize", schedule);
      document.removeEventListener("visibilitychange", schedule);
    };
  }, [status.attached]);

  useEffect(() => {
    const disable = () => send({ type: "disable" });
    const pause = () => {
      setFocused(false);
      send({ type: "pause" });
    };
    const resume = () => setFocused(true);
    window.addEventListener("blur", pause);
    window.addEventListener("focus", resume);
    window.addEventListener("pagehide", disable);
    return () => {
      window.removeEventListener("blur", pause);
      window.removeEventListener("focus", resume);
      window.removeEventListener("pagehide", disable);
    };
  }, [send]);

  useEffect(() => {
    const stream = status.stream;
    if (stream === null || !canvas.current) return;
    let active = true;
    const stop = play(
      stream,
      canvas.current,
      (width, height) => {
        void request({
          type: "picture",
          inner: duoScreen({ width, height }) === "inner",
          stream,
          width,
          height,
        }).catch(() => fail("Cannot display video. Please reconnect."));
      },
      fail,
    );
    function fail(message: string) {
      if (!active) return;
      setError(message);
      void request({ type: "stopReceiver" }).catch((e) => setError(String(e)));
    }
    stopVideo.current = () => {
      active = false;
      stop();
    };
    return () => {
      stopVideo.current?.();
      stopVideo.current = null;
      void clearSize().catch((e: unknown) => setError(String(e)));
    };
  }, [status.stream]);

  useEffect(() => {
    if (status.token === null && status.stream === null) return;
    if (status.token !== null) stage.current?.focus({ preventScroll: true });
    const escape = (event: globalThis.KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        send({ type: "disable" });
      }
    };
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, [send, status.token, status.stream]);

  const canReverse = status.bundled && armed && settings.mode !== "pointer";
  const rotateLabel = precise ? "Rotate aim 90°" : "Reverse tap direction";
  function reverse() {
    if (canReverse && !paused) send({ type: "reverse", ticket: status.ticket });
  }
  function key(event: KeyboardEvent) {
    if (
      canReverse &&
      event.ctrlKey &&
      !event.altKey &&
      !event.shiftKey &&
      event.code === "KeyR"
    ) {
      event.preventDefault();
      if (!event.repeat) reverse();
      return;
    }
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
      (settings.mode === "touch" && !(event.buttons & 1))
    )
      return;
    const elapsed = event.timeStamp - lastMove.current;
    const position = point(event);
    if (precise) {
      preciseWheel.current.reset();
      // Send the final hover even when the mouse stops between BLE updates.
      cancelHover();
      if (paused) return;
      if (elapsed < 30) {
        const timestamp = event.timeStamp;
        hoverTimer.current = window.setTimeout(() => {
          hoverTimer.current = undefined;
          lastMove.current = timestamp;
          input({ type: "move", point: position });
        }, 30 - elapsed);
        return;
      }
    } else if (elapsed < 16) return;
    lastMove.current = event.timeStamp;
    input({ type: "move", point: position });
  }

  function attach() {
    send(
      status.attached
        ? { type: "detach" }
        : { type: "attach", area: area(stage.current!) },
    );
  }
  function guidance() {
    if (status.layoutPending) return "Adjusting input to the window size…";
    if (paused) return "Click the mirror to resume and tap.";
    if (armed) {
      if (precise)
        return "Check the iPhone pointer before clicking. Ctrl+R rotates aim.";
      return settings.mode === "pointer"
        ? "Click at the iPhone pointer. Esc stops input."
        : "Click, hold or drag in the mirror. Esc stops input.";
    }
    if (!status.attached) return "Attach a live video window to begin.";
    if (!status.bluetooth) return "Start Bluetooth to pair your iPhone.";
    if (!ready)
      return settings.mode === "touch"
        ? "Waiting for touch control."
        : "Waiting for pointer control.";
    if (precise)
      return "Enable AssistiveTouch on iPhone, then check the pointer.";
    if (status.savedSettings) return "Control is off for this phone.";
    return status.bundled
      ? "Allow future control of this phone?"
      : "Confirm this is the mirrored phone before enabling input.";
  }
  const problem =
    error ||
    status.error ||
    (precise && mouse && !absolute
      ? "Precise unavailable. Re-pair Bluetooth once."
      : "");
  const message = problem || guidance();

  return (
    <main
      className={simple ? "simple" : status.bundled ? "connected" : ""}
      onContextMenu={(e) => e.preventDefault()}
    >
      <header>
        <img src={logo} width={28} height={28} alt="" />
        <strong>Nearside</strong>
        <span
          className={
            "badge" + (paused ? " paused" : status.attached ? " live" : "")
          }
        >
          <i />
          {paused
            ? "Input paused"
            : armed
              ? "Input active"
              : status.attached
                ? "Mirroring"
                : status.receiverPin
                  ? "Waiting for iPhone"
                  : "Standby"}
        </span>
        {status.attached &&
          status.display &&
          status.monitor &&
          status.stream !== null && (
            <MirrorSize
              key={status.display.key + status.monitor.id}
              stream={status.stream}
              display={status.display}
              monitor={status.monitor}
              stage={stage}
              pause={() => send({ type: "pause" })}
              onError={setError}
            />
          )}
        {status.bundled ? (
          status.stream !== null || status.receiverPin ? (
            <button
              className="subtle disconnect"
              aria-label={status.attached ? "Disconnect" : "Stop receiver"}
              title={status.attached ? "Disconnect" : "Stop receiver"}
              onClick={() => send({ type: "stopReceiver" })}
            >
              <Square />
              <span>{status.attached ? "Disconnect" : "Stop receiver"}</span>
            </button>
          ) : status.remembered ? (
            <button className="subtle" onClick={() => send({ type: "forget" })}>
              Forget control
            </button>
          ) : null
        ) : (
          <button className="subtle" disabled={armed} onClick={attach}>
            {status.attached ? <Unlink /> : <Link2 />}
            {status.attached ? "Detach" : "Attach UxPlay"}
          </button>
        )}
      </header>
      <div
        className={"stage" + (armed && !paused ? " armed" : "")}
        ref={stage}
        role="application"
        aria-label="iPhone mirror"
        tabIndex={armed ? 0 : -1}
        onKeyDown={key}
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={(e) => {
          if (!e.isPrimary || e.button !== 0) return;
          if (precise && hoverTimer.current !== undefined)
            input({ type: "move", point: point(e) });
          input({ type: "up" });
        }}
        onPointerCancel={() => input({ type: "leave" })}
        onLostPointerCapture={() => input({ type: "up" })}
        onPointerLeave={() => input({ type: "leave" })}
        onWheel={(e) => {
          if (!armed || paused || e.ctrlKey || e.buttons & 1 || !e.deltaY)
            return;
          const position = point(e);
          if (precise) {
            cancelHover();
            preciseWheel.current.push(e.deltaY, e.deltaMode, (down) =>
              input({ type: "wheel", point: position, down }),
            );
            return;
          }
          if (
            e.timeStamp - lastScroll.current <
            (settings.mode === "touch" ? 170 : 40)
          )
            return;
          lastScroll.current = e.timeStamp;
          input({ type: "wheel", point: position, down: e.deltaY > 0 });
        }}
      >
        {status.stream !== null && (
          <canvas
            hidden={!status.attached}
            key={status.stream}
            ref={canvas}
            aria-label="Live iPhone display"
          />
        )}
        {!status.attached && (
          <section className="setup">
            {status.receiverPin ? (
              <>
                <Airplay className="broadcast" />
                <h1>Choose Nearside on your iPhone</h1>
                <p>Control Center → Screen Mirroring → Nearside</p>
                <div className="code-card">
                  <span>AirPlay code</span>
                  <output className="pin" aria-label="AirPlay code">
                    {status.receiverPin}
                  </output>
                </div>
                <p className="retry">
                  Enter the code if prompted. Your screen will appear here.
                </p>
              </>
            ) : (
              <>
                <div className="diagram" aria-hidden="true">
                  <Monitor />
                  <span>
                    <Airplay />
                  </span>
                  <Smartphone />
                </div>
                <h1>Mirror your iPhone</h1>
                {status.bundled ? (
                  <p>Keep your iPhone nearby on the same network.</p>
                ) : (
                  <p>Start UxPlay, then attach the video window.</p>
                )}
                <button
                  className="primary"
                  onClick={() => {
                    setError("");
                    void launch().catch((e) => setError(String(e)));
                  }}
                >
                  <Play />
                  {status.bundled ? "Connect iPhone" : "Start UxPlay…"}
                </button>
                {status.bundled && (
                  <p className="retry">
                    {status.remembered
                      ? "Starts AirPlay and restores control for your approved phone."
                      : "Starts AirPlay and Bluetooth. You choose when to allow control."}
                  </p>
                )}
              </>
            )}
            {simple && problem && (
              <p role="alert" className="error">
                {problem}
              </p>
            )}
          </section>
        )}
      </div>
      {!simple && (
        <>
          <div className="toolbar">
            {armed ? (
              <>
                <button
                  className="subtle"
                  title="Home"
                  aria-label="Home"
                  disabled={!consumer}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => input({ type: "home", twice: false })}
                >
                  <House />
                  <span>Home</span>
                </button>
                <button
                  className="subtle"
                  disabled={!consumer}
                  onMouseDown={(e) => e.preventDefault()}
                  title="App switcher"
                  aria-label="App switcher"
                  onClick={() => input({ type: "home", twice: true })}
                >
                  <Layers />
                  <span>App switcher</span>
                </button>
                {canReverse && (
                  <button
                    className="subtle"
                    title={rotateLabel + " (Ctrl+R)"}
                    aria-label={rotateLabel}
                    disabled={status.layoutPending}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={reverse}
                  >
                    <RotateCw />
                  </button>
                )}
                <span className="keys">
                  {keyboard ? (
                    <Keyboard aria-label="Keyboard on" />
                  ) : (
                    <KeyboardOff aria-label="Keyboard off" />
                  )}
                  {modeNames[settings.mode]}
                  {precise &&
                    settings.orientation !== "portrait" &&
                    " " + angles[settings.orientation]}
                </span>
              </>
            ) : (
              <>
                <label>
                  <Smartphone />
                  <select
                    aria-label={precise ? "Pointer rotation" : "Orientation"}
                    value={settings.orientation}
                    onChange={(e) =>
                      setSettings({
                        ...settings,
                        orientation: e.target.value as Settings["orientation"],
                      })
                    }
                  >
                    {precise ? (
                      Object.entries(angles).map(([key, value]) => (
                        <option key={key} value={key}>
                          {value}
                        </option>
                      ))
                    ) : (
                      <>
                        <option value="portrait">Portrait</option>
                        <option value="topLeft">Top left</option>
                        <option value="topRight">Top right</option>
                        <option value="upsideDown">Upside down</option>
                      </>
                    )}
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
                    <option value="full">
                      {status.bundled ? "Auto" : "Full frame"}
                    </option>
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
                    value={settings.mode}
                    onChange={(e) => {
                      const mode = e.target.value as Settings["mode"];
                      const wide =
                        status.display &&
                        status.display.width > status.display.height;
                      setSettings({
                        ...settings,
                        mode,
                        orientation:
                          mode === "precise"
                            ? "portrait"
                            : precise
                              ? wide
                                ? "topRight"
                                : "portrait"
                              : settings.orientation,
                      });
                    }}
                  >
                    <option value="touch">Zoom tap</option>
                    <option value="precise">Precise</option>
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
                    : status.sentMode === settings.mode && armed && !paused
                      ? settings.mode === "touch"
                        ? "Touch sequence sent"
                        : "Pointer release sent"
                      : status.connection || "Bluetooth is off"}
                </span>
              </div>
              <p className={problem ? "error" : ""} title={message}>
                {message}
              </p>
            </div>
            <div className="actions">
              <button
                className={
                  status.bundled && status.bluetooth ? "stop-bluetooth" : ""
                }
                title={status.bluetooth ? "Stop Bluetooth" : "Start Bluetooth"}
                disabled={pending}
                onClick={() =>
                  send({ type: "bluetooth", start: !status.bluetooth })
                }
              >
                <Bluetooth />
                <span>{status.bluetooth ? "Stop" : "Start"} Bluetooth</span>
              </button>
              <button
                role="switch"
                aria-label="iPhone input"
                aria-checked={armed}
                className={armed ? "input-toggle enabled" : "input-toggle"}
                hidden={status.bundled && !status.bluetooth}
                disabled={!armed && !canEnable}
                onClick={() =>
                  send(
                    armed
                      ? { type: "disable" }
                      : { type: "enable", ticket: status.ticket, settings },
                  )
                }
              >
                {(!status.bundled || armed) && (
                  <span className="track" aria-hidden="true" />
                )}
                {armed
                  ? status.bundled
                    ? "Control"
                    : "Disable input"
                  : status.bundled && !status.savedSettings
                    ? "Allow & remember"
                    : "Enable input"}
                {armed && <kbd>Esc</kbd>}
              </button>
            </div>
          </footer>
        </>
      )}
    </main>
  );
}
