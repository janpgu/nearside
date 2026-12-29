import { useCallback, useEffect, useRef, useState } from "react";
import { useConnection } from "./useConnection";
import { useBorderlessControls } from "./useBorderlessControls";
import { useMirrorInput } from "./useMirrorInput";
import { Transfers } from "./Transfers";
import {
  ArrowLeftRight,
  Settings as Gear,
  Camera,
  CircleHelp,
  Square,
  X,
} from "lucide-react";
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
import { Diagnostics, ConnectionHelp } from "./Setup";
import { Welcome } from "./Welcome";
import logo from "../assets/icon.svg";
import wordmark from "../assets/wordmark.svg";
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
    idle,
    live,
    pending,
    error: problem,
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
  const [transfers, setTransfers] = useState(false);
  const help = useRef<HTMLDialogElement>(null);
  const [notice, setNotice] = useState("");
  const [recordingError, setRecordingError] = useState("");
  const shooting = useRef(false);
  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(""), 4000);
    return () => window.clearTimeout(timer);
  }, [notice]);
  const [mode, setMode] = useState(standardWindow);
  const changing = useRef(false);
  const compact = live && mode.compact;
  const agentBar = compact && !!status.agent?.access;
  const edge = useBorderlessControls(compact, agentBar);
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
      case "home":
      case "switcher":
        if (status.available[2])
          input({ type: "home", twice: action === "switcher" });
        break;
    }
  });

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
        !status.attached
          ? "simple"
          : compact
            ? "connected compact"
            : "connected"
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
                fullscreen={mode.fullscreen}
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
                change={(next) => void changeMode(next)}
                pause={() => send({ type: "pause" })}
                restoreFocus={focusMirror}
                onError={setError}
              >
                <AudioControls
                  key={"audio-" + status.stream}
                  stream={status.stream}
                  send={send}
                />
                <div className="tool-group">
                  <button
                    onClick={(e) => {
                      e.currentTarget.closest("dialog")?.close();
                      setTransfers(true);
                    }}
                  >
                    <ArrowLeftRight /> Transfers
                  </button>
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
                  <PerformancePanel
                    key={"performance-" + status.stream}
                    stats={stats}
                  />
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
                  <RecordButton
                    stats={stats}
                    ref={recordButton}
                    options={recording}
                    key={status.stream}
                    stream={status.stream}
                    canvas={canvas}
                    notify={(message, outcome) => {
                      setRecordingError(outcome === "failed" ? message : "");
                      if (outcome === "saved") setNotice(message);
                    }}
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
            <img
              className="app-icon"
              src={logo}
              width={28}
              height={28}
              alt=""
            />
            <img
              className="wordmark"
              src={wordmark}
              width={86}
              alt="Nearside"
            />
            <button
              className="icon end transfer-button"
              title="Transfers"
              aria-label="Transfers"
              onClick={() => setTransfers(true)}
            >
              <ArrowLeftRight />
              {idle && <span>Transfers</span>}
            </button>
            {idle && (
              <button
                className="icon"
                title="Connection help"
                aria-label="Connection help"
                onClick={() => help.current?.showModal()}
              >
                <CircleHelp />
              </button>
            )}
            {(idle || status.standby) && (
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
        {!idle && (
          <button
            className="disconnect icon"
            aria-label={status.attached ? "Disconnect" : "Stop receiver"}
            title={status.attached ? "Disconnect" : "Stop receiver"}
            onClick={() => send({ type: "stopReceiver" })}
          >
            <Square />
            <span>{status.attached ? "Disconnect" : "Stop receiver"}</span>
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
            status={status}
            starting={starting || updates.installing}
            problem={problem}
            connect={connect}
            update={updates.version && idle ? updates.action : null}
          />
        )}
      </div>
      {status.attached && (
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
      <div className="notices">
        {notice && (
          <div role="status" className="notice capture-feedback">
            {notice}
          </div>
        )}
        {recordingError && (
          <div className="notice recording-warning">
            <p role="alert">{recordingError}</p>
            <button
              className="icon"
              aria-label="Dismiss recording warning"
              onClick={() => {
                setRecordingError("");
                focusMirror();
              }}
            >
              <X />
            </button>
          </div>
        )}
        {status.attached && problem && (
          <div role="alert" className="notice">
            {problem}
          </div>
        )}
      </div>
      {status.attached && feedback && (
        <span className="sr-only">{feedback}</span>
      )}
      {(live || idle || status.standby) && (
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
      {transfers && <Transfers onClose={() => setTransfers(false)} />}
      {!status.attached && (
        <ConnectionHelp
          help={help}
          status={status}
          idle={idle}
          update={updates.action}
          forget={() => send({ type: "forget" })}
        />
      )}
    </main>
  );
}
