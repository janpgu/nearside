import { useCallback, useEffect, useRef, useState } from "react";
import { area } from "./bridge";
import { useConnection } from "./useConnection";
import { useBorderlessControls } from "./useBorderlessControls";
import { useMirrorInput } from "./useMirrorInput";
import {
  Settings as Gear,
  ScanText,
  Camera,
  CircleHelp,
  Link2,
  Unlink,
  Square,
  X,
} from "lucide-react";
import { ExtractText } from "./ExtractText";
import { EdgeControl } from "./EdgeControl";
import { useShortcuts } from "./Shortcuts";
import { Preferences, useGestures } from "./Preferences";
import { AudioControls } from "./AudioControls";
import { defaults as recordingDefaults } from "./recordOptions";
import { RecordButton } from "./RecordButton";
import { AgentButton, AgentSession } from "./Agent";
import { screenshot } from "./capture";
import { Controls } from "./Controls";
import { useUpdates } from "./useUpdates";
import { PerformancePanel } from "./PerformancePanel";
import { Diagnostics, Guide } from "./Setup";
import { Welcome } from "./Welcome";
import logo from "../assets/icon.svg";
import {
  MirrorTools,
  borderless,
  pictureInPicture,
  standardWindow,
  setWindowMode,
  type WindowMode,
} from "./MirrorTools";
import { MirrorSize } from "./MirrorSize";
import "./style.css";

export function App() {
  const {
    status,
    settings,
    canvas,
    stats,
    starting,
    pending,
    error,
    setError,
    dispatch,
    connect,
  } = useConnection();
  const preferences = useRef<HTMLDialogElement>(null);
  const gestures = useGestures();
  const [recording, setRecording] = useState(recordingDefaults);
  const { stage, armed, paused, precise, bindings, send, input, focusMirror } =
    useMirrorInput(status, settings, dispatch, gestures.values);
  const updates = useUpdates(status.updates === true);
  const help = useRef<HTMLDialogElement>(null);
  const [notice, setNotice] = useState("");
  const [extract, setExtract] = useState<number>();
  const shooting = useRef(false);
  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(""), 4000);
    return () => window.clearTimeout(timer);
  }, [notice]);
  const [mode, setMode] = useState(standardWindow);
  const changing = useRef(false);
  const live = status.bundled && status.attached && status.stream !== null;
  const compact = live && mode.compact;
  const agentBar = compact && !!status.agent?.access;
  const edge = useBorderlessControls(compact, agentBar);
  const simple = status.bundled && !status.attached;
  const takeShot = useCallback(async () => {
    if (shooting.current || !live || status.stream === null || !canvas.current)
      return;
    shooting.current = true;
    try {
      const { file, copied } = await screenshot(canvas.current, status.stream);
      const saved = "Saved to Pictures → Nearside → " + file;
      setNotice(
        copied
          ? `Copied to clipboard. ${saved}`
          : `${saved}. Couldn’t copy to clipboard.`,
      );
    } catch (e) {
      setNotice(String(e));
    } finally {
      shooting.current = false;
    }
  }, [live, status.stream, canvas]);
  const changeMode = useCallback(
    async (next: WindowMode) => {
      if (!live || changing.current) return;
      changing.current = true;
      send({ type: "pause" });
      try {
        await setWindowMode(next);
        setMode(next);
        if (next.compact && !mode.compact)
          stage.current?.focus({ preventScroll: true });
      } catch (e) {
        setError(String(e));
      } finally {
        changing.current = false;
      }
    },
    [live, send, setError, mode.compact, stage],
  );
  useEffect(() => {
    if (!live && (mode.compact || mode.pinned)) {
      changing.current = true;
      void setWindowMode(standardWindow)
        .then(() => setMode(standardWindow))
        .catch((e) => setError(String(e)))
        .finally(() => {
          changing.current = false;
        });
    }
  }, [live, mode, setError]);
  const recordButton = useRef<HTMLButtonElement>(null);
  const shortcuts = useShortcuts(live && !status.clickThrough, (action) => {
    switch (action) {
      case "screenshot":
        void takeShot();
        break;
      case "borderless":
        void changeMode(borderless(mode));
        break;
      case "floating":
        void changeMode(pictureInPicture(mode));
        break;
      case "record":
        recordButton.current?.click();
        break;
      case "extract":
        send({ type: "pause" });
        if (status.stream !== null) setExtract(status.stream);
        break;
      case "home":
      case "switcher":
        if (status.available[2])
          input({ type: "home", twice: action === "switcher" });
        break;
    }
  });

  function attach() {
    send(
      status.attached
        ? { type: "detach" }
        : { type: "attach", area: area(stage.current!) },
    );
  }
  const problem = error || status.error || "";
  const waiting =
    status.recovering || status.receiverPin !== null || status.stream !== null;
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
  return (
    <main
      className={
        simple ? "simple" : compact ? "connected compact" : "connected"
      }
      data-reveal={edge}
      onContextMenu={(e) => e.preventDefault()}
    >
      <header>
        {status.attached ? (
          <>
            {status.agent && (
              <AgentSession
                key={status.agent.id}
                agent={status.agent}
                canvas={canvas}
                armed={armed}
                revision={status.display?.revision}
                onError={setError}
              />
            )}
            {!status.agent?.access && (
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
            )}
            {status.display && status.monitor && status.stream !== null && (
              <MirrorSize
                key={status.display.key + status.monitor.id}
                floating={mode.floating}
                layout={
                  agentBar ? "agent" : compact ? "borderless" : "standard"
                }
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
                agent={!!status.agent}
                shortcuts={shortcuts.values}
                notify={setNotice}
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
                      preferences.current?.showModal();
                    }}
                  >
                    <Gear />
                    Preferences
                  </button>
                </div>
                <Diagnostics status={status} />
                {stats && (
                  <PerformancePanel key={status.stream} stats={stats} />
                )}
                <div className="tool-group">
                  <button
                    onClick={(e) => {
                      e.currentTarget.closest("dialog")?.close();
                      void takeShot();
                    }}
                  >
                    <Camera />
                    Screenshot
                    {shortcuts.values.screenshot && (
                      <kbd>{shortcuts.values.screenshot}</kbd>
                    )}
                  </button>
                  <button
                    onClick={(e) => {
                      e.currentTarget.closest("dialog")?.close();
                      if (status.stream !== null) setExtract(status.stream);
                    }}
                  >
                    <ScanText />
                    Extract text
                    {shortcuts.values.extract && (
                      <kbd>{shortcuts.values.extract}</kbd>
                    )}
                  </button>
                  <RecordButton
                    stats={stats}
                    ref={recordButton}
                    options={recording}
                    key={status.stream}
                    stream={status.stream}
                    canvas={canvas}
                    notify={setNotice}
                  />
                </div>
                {!status.agent && (
                  <div className="tool-group">
                    <AgentButton stream={status.stream} onError={setError} />
                  </div>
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
            {status.bundled && !waiting && (
              <button
                className="icon"
                aria-label="Preferences"
                title="Preferences"
                onClick={() => preferences.current?.showModal()}
              >
                <Gear />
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
        {...bindings}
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
            help={() => help.current?.showModal()}
            bundled={status.bundled}
            recovering={status.recovering}
            pin={status.receiverPin}
            remembered={status.remembered}
            starting={starting || waiting || updates.installing}
            problem={problem}
            connect={connect}
            update={updates.version && !waiting ? updates.action : null}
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
      {status.bundled && (live || !waiting) && (
        <Preferences
          key={live ? "live" : "idle"}
          panel={preferences}
          live={live}
          shortcuts={shortcuts}
          gestures={gestures}
          recording={recording}
          changeRecording={setRecording}
          restoreFocus={focusMirror}
        />
      )}
      {live && extract === status.stream && (
        <ExtractText
          source={canvas}
          close={() => {
            setExtract(undefined);
            focusMirror();
          }}
        />
      )}
      {simple && status.bundled && (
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
            <Diagnostics status={status} />
            <Guide replay />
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
            {!waiting && (
              <>
                <h2>Software updates</h2>
                {updates.action}
              </>
            )}
            {!waiting && status.remembered && (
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
