import {
  useCallback,
  useEffect,
  useEffectEvent,
  useRef,
  useState,
  type KeyboardEvent,
  type PointerEvent,
} from "react";
import { Camera, CircleHelp, Link2, Unlink, Square, X } from "lucide-react";
import { EdgeControl } from "./EdgeControl";
import { AudioControls } from "./AudioControls";
import { RecordButton } from "./RecordButton";
import { screenshot } from "./capture";
import { Controls } from "./Controls";
import { Welcome } from "./Welcome";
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
import {
  MirrorTools,
  standardWindow,
  setWindowMode,
  type WindowMode,
} from "./MirrorTools";
import { MirrorSize } from "./MirrorSize";
import { clearSize, duoScreen } from "./sizing";
import { play } from "./video";
import { PreciseWheel } from "./wheel";
import "./style.css";

const initial: Settings = {
  mode: "precise",
  orientation: "portrait",
  ratio: "full",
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
  const [settings, setSettings] = useState<Settings>(initial);
  const [starting, setStarting] = useState(false);
  const help = useRef<HTMLDialogElement>(null);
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
  const [translateKeys, setTranslateKeys] = useState(() => {
    try {
      return localStorage.getItem("keyboard") === "qwertz";
    } catch {
      return false;
    }
  });
  const [notice, setNotice] = useState("");
  const shooting = useRef(false);
  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(""), 4000);
    return () => window.clearTimeout(timer);
  }, [notice]);
  const [mode, setMode] = useState(standardWindow);
  const changing = useRef(false);
  const live = status.bundled && status.attached && status.stream !== null;
  const simple = status.bundled && !status.attached;
  const armed = status.token !== null;
  const paused = armed && (!focused || status.layoutPending);
  const keyboard = status.available[3];
  const precise = settings.mode === "precise";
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
    if (
      status.token === null ||
      status.layoutPending ||
      document.querySelector("dialog[open]")
    )
      return;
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
          else if (next.ticket !== lastTicket.current)
            setSettings(
              next.savedSettings ??
                (next.bundled ? initial : { ...initial, mode: "touch" }),
            );
          if (next.receiverPin || next.stream !== null || next.error)
            setStarting(false);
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

  const takeShot = useCallback(async () => {
    if (shooting.current || !live || status.stream === null || !canvas.current)
      return;
    shooting.current = true;
    try {
      const file = await screenshot(canvas.current, status.stream);
      setNotice("Saved to Pictures → Nearside → " + file);
    } catch (e) {
      setNotice(String(e));
    } finally {
      shooting.current = false;
    }
  }, [live, status.stream]);
  const changeMode = useCallback(
    async (next: WindowMode) => {
      if (!live || changing.current) return;
      changing.current = true;
      send({ type: "pause" });
      try {
        await setWindowMode(next);
        setMode(next);
      } catch (e) {
        setError(String(e));
      } finally {
        changing.current = false;
      }
    },
    [live, send],
  );
  useEffect(() => {
    if (!live && (mode.compact || mode.pinned)) {
      void setWindowMode(standardWindow).catch((e) => setError(String(e)));
      setMode(standardWindow);
    }
  }, [live, mode]);
  useEffect(() => {
    if (!live) return;
    function toggle(e: globalThis.KeyboardEvent) {
      if (
        e.key === "F8" &&
        !e.altKey &&
        !e.ctrlKey &&
        !e.metaKey &&
        !e.shiftKey
      ) {
        e.preventDefault();
        if (!e.repeat && !document.querySelector("dialog[open]"))
          void takeShot();
        return;
      }
      if (e.key !== "F11") return;
      e.preventDefault();
      if (!e.repeat && !document.querySelector("dialog[open]"))
        void changeMode({ ...mode, compact: !mode.compact });
    }
    window.addEventListener("keydown", toggle);
    return () => window.removeEventListener("keydown", toggle);
  }, [live, mode, changeMode, takeShot]);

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
        document.querySelector<HTMLDialogElement>("dialog[open]")?.close();
        send({ type: "disable" });
      }
    };
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, [send, status.token, status.stream]);

  const canReverse = status.bundled && armed && settings.mode !== "pointer";
  function reverse() {
    if (canReverse && !paused && !document.querySelector("dialog[open]"))
      send({ type: "reverse", ticket: status.ticket });
  }
  function key(event: KeyboardEvent) {
    if (
      status.bundled &&
      armed &&
      keyboard &&
      event.ctrlKey &&
      !event.shiftKey &&
      !event.altKey &&
      !event.metaKey &&
      !event.nativeEvent.isComposing &&
      (event.code === "KeyC" || event.code === "KeyV")
    ) {
      event.preventDefault();
      if (!event.repeat) input({ type: "edit", paste: event.code === "KeyV" });
      return;
    }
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
      translateKeys &&
      status.bundled &&
      keyboard &&
      armed &&
      !event.nativeEvent.isComposing &&
      !event.metaKey &&
      ((!event.ctrlKey && !event.altKey) || event.getModifierState("AltGraph"))
    ) {
      if (event.key === "Dead") return;
      if (event.key.length === 1) {
        event.preventDefault();
        input({ type: "character", value: event.key });
        return;
      }
    }
    if (
      !armed ||
      !keyboard ||
      event.ctrlKey ||
      event.metaKey ||
      event.altKey ||
      event.nativeEvent.isComposing ||
      ["Escape", "Tab", "Shift", "F11", "F8"].includes(event.key)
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
  const problem = error || status.error || "";
  const waiting = status.receiverPin !== null || status.stream !== null;
  const stateLabel = paused
    ? "Input paused"
    : armed
      ? "Input active"
      : "Mirroring";
  const feedback =
    armed && !paused && status.sentMode === settings.mode
      ? settings.mode === "touch"
        ? "Touch sequence sent"
        : "Pointer release sent"
      : "";
  function connect() {
    setError("");
    setStarting(status.bundled);
    void launch().catch((e: unknown) => {
      setStarting(false);
      setError(String(e));
    });
  }
  function focusMirror() {
    if (armed) stage.current?.focus({ preventScroll: true });
  }
  return (
    <main
      className={
        simple
          ? "simple"
          : live && mode.compact
            ? "connected compact"
            : "connected"
      }
      onContextMenu={(e) => e.preventDefault()}
    >
      <header>
        {status.attached ? (
          <>
            <span
              className={
                "badge" + (paused ? " paused" : armed ? " active" : "")
              }
              role="status"
              title={
                paused ? "Click the mirror to resume" : feedback || stateLabel
              }
            >
              <i />
              {stateLabel}
            </span>
            {status.display && status.monitor && status.stream !== null && (
              <MirrorSize
                key={status.display.key + status.monitor.id + mode.compact}
                stream={status.stream}
                display={status.display}
                monitor={status.monitor}
                stage={stage}
                pause={() => send({ type: "pause" })}
                onError={setError}
              />
            )}
            {live && status.stream !== null && (
              <MirrorTools
                mode={mode}
                change={changeMode}
                pause={() => send({ type: "pause" })}
                restoreFocus={focusMirror}
                onError={setError}
              >
                <AudioControls
                  key={status.stream}
                  stream={status.stream}
                  send={send}
                />
                <div className="tool-group">
                  <button
                    onClick={(e) => {
                      e.currentTarget.closest("dialog")?.close();
                      void takeShot();
                    }}
                  >
                    <Camera />
                    Screenshot<kbd>F8</kbd>
                  </button>
                  <RecordButton
                    key={status.stream}
                    stream={status.stream}
                    canvas={canvas}
                    notify={setNotice}
                  />
                </div>
                <div className="tool-group">
                  <button
                    role="switch"
                    aria-checked={translateKeys}
                    onClick={() => {
                      setTranslateKeys(!translateKeys);
                      try {
                        localStorage.setItem(
                          "keyboard",
                          translateKeys ? "physical" : "qwertz",
                        );
                      } catch {
                        setError("Could not save your keyboard preference.");
                      }
                    }}
                  >
                    Swiss German / German
                    <i />
                  </button>
                </div>
                {translateKeys && (
                  <p>
                    Set the iPhone hardware keyboard to U.S. Nearside translates
                    Windows characters for that layout.
                  </p>
                )}
                {precise && status.token !== null && status.display && (
                  <EdgeControl
                    key={"edge-" + status.token}
                    token={status.token}
                    revision={status.display.revision}
                    paused={paused}
                    onError={setError}
                  />
                )}
              </MirrorTools>
            )}
          </>
        ) : (
          <>
            <img src={logo} width={26} height={26} alt="" />
            <strong>Nearside</strong>
            {status.bundled && !waiting && (
              <button
                className="icon end"
                title="Connection help"
                aria-label="Connection help"
                onClick={() => help.current?.showModal()}
              >
                <CircleHelp />
              </button>
            )}
          </>
        )}
        {status.bundled ? (
          waiting && (
            <button
              className="disconnect icon"
              aria-label={status.attached ? "Disconnect" : "Stop receiver"}
              title={status.attached ? "Disconnect" : "Stop receiver"}
              onClick={() => send({ type: "stopReceiver" })}
            >
              <Square />
              <span>{status.attached ? "Disconnect" : "Stop receiver"}</span>
            </button>
          )
        ) : (
          <button className="end" disabled={armed} onClick={attach}>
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
          <Welcome
            bundled={status.bundled}
            pin={status.receiverPin}
            remembered={status.remembered}
            starting={starting || waiting}
            problem={problem}
            connect={connect}
          />
        )}
      </div>
      {!simple && (
        <Controls
          key={status.token}
          status={status}
          settings={settings}
          pending={pending}
          problem={problem}
          paused={paused}
          send={send}
          input={input}
          restoreFocus={focusMirror}
        />
      )}
      {notice && !problem && (
        <div role="status" className="notice capture-feedback">
          {notice}
        </div>
      )}
      {status.attached && problem && (
        <div role="alert" className="notice">
          {problem}
        </div>
      )}
      {status.attached && feedback && (
        <span className="sr-only">{feedback}</span>
      )}
      {simple && !waiting && (
        <dialog ref={help} aria-label="Connection help">
          <div className="help">
            <div className="size-title">
              <strong>Connection help</strong>
              <button
                className="icon"
                aria-label="Close help"
                onClick={() => help.current?.close()}
              >
                <X />
              </button>
            </div>
            <h2>Mirror your screen</h2>
            <p>
              Connect both devices to the same trusted network. Ethernet works
              too. Choose Connect iPhone, then open Control Center on your
              iPhone and select Screen Mirroring → Nearside.
            </p>
            <h2>Use your mouse and keyboard</h2>
            <p>
              Keep Bluetooth on. On iPhone, enable Settings → Accessibility →
              Touch → AssistiveTouch. Select Set up control after the picture
              appears.
            </p>
            {status.remembered && (
              <>
                <h2>Approved phone</h2>
                <p>
                  Forget control to ask for permission next time. Bluetooth
                  pairing stays in place.
                </p>
                <button
                  className="quiet"
                  onClick={() => {
                    send({ type: "forget" });
                    help.current?.close();
                  }}
                >
                  Forget control
                </button>
              </>
            )}
          </div>
        </dialog>
      )}
    </main>
  );
}
