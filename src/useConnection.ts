import { useMemo, useCallback, useEffect, useRef, useState } from "react";
import {
  getStatus,
  request,
  type Settings,
  type Status,
  type Request,
} from "./bridge";
import { clearSize, duoScreen } from "./sizing";
import { play, FrameStats } from "./video";

const initial: Settings = {
  mode: "precise",
  orientation: "portrait",
  ratio: "full",
};

const empty: Status = {
  clickThrough: false,
  updates: false,
  recovering: false,
  standby: false,
  agent: null,
  profileCount: 0,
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

function isIdle(status: Status) {
  return (
    !status.attached &&
    !status.recovering &&
    status.receiverPin === null &&
    status.stream === null
  );
}

export function useConnection() {
  const [status, setStatus] = useState(empty);
  const stats = useMemo(
    () => (status.stream === null ? null : new FrameStats()),
    [status.stream],
  );
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState("");
  const [videoError, setVideoError] = useState("");
  const [pending, setPending] = useState(false);
  const stopVideo = useRef<(() => void) | null>(null);
  const canvas = useRef<HTMLCanvasElement>(null);

  const settings = status.activeSettings ?? status.savedSettings ?? initial;
  const dispatch = useCallback((command: Request) => {
    if (
      command.type !== "input" &&
      command.type !== "layout" &&
      command.type !== "blur" &&
      command.type !== "pause"
    )
      setError("");
    // Keep reading until Rust accepts disconnect. Capture the old decoder
    // so a delayed reply cannot close a replacement stream.
    const stop = command.type === "stopReceiver" ? stopVideo.current : null;
    if (command.type === "startReceiver") {
      setStarting(true);
      setVideoError("");
    }
    if (command.type === "stopReceiver") setVideoError("");
    if (command.type === "bluetooth") setPending(true);
    void request(command)
      .then(() => stop?.())
      .catch((e: unknown) => {
        if (command.type === "bluetooth") setPending(false);
        if (command.type === "startReceiver") setStarting(false);
        setError(String(e));
      });
  }, []);
  useEffect(() => {
    let active = true;
    let timer: number | undefined;
    let previous = empty;
    let lastSnapshot = "";
    async function refresh() {
      timer = undefined;
      try {
        const next = await getStatus();
        if (active) {
          // Status is a small, ordered JSON snapshot from Rust. Keep object
          // references stable when a poll reports no change.
          const snapshot = JSON.stringify(next);
          // Layout retries depend on each poll until Windows accepts the bounds.
          if (next.layoutPending || snapshot !== lastSnapshot) {
            lastSnapshot = snapshot;
            setStatus(next);
          }
          if (
            next.attached &&
            (!previous.attached || next.stream !== previous.stream)
          )
            setVideoError("");
          if (next.ticket !== previous.ticket || !isIdle(next) || next.error)
            setStarting(false);
          if (
            (previous.attached && !next.attached) ||
            next.bluetooth !== previous.bluetooth ||
            next.error
          )
            setPending(false);
          previous = next;
        }
      } catch (e) {
        if (active) setError(String(e));
      }
      const idle =
        document.visibilityState === "hidden" &&
        !previous.attached &&
        !previous.layoutPending;
      if (active) timer = window.setTimeout(refresh, idle ? 1000 : 180);
    }
    function resume() {
      // An in-flight poll will schedule its own successor at the visible rate.
      if (document.visibilityState !== "visible" || timer === undefined) return;
      window.clearTimeout(timer);
      void refresh();
    }
    document.addEventListener("visibilitychange", resume);
    void refresh();
    return () => {
      document.removeEventListener("visibilitychange", resume);
      active = false;
      window.clearTimeout(timer);
    };
  }, []);

  useEffect(() => {
    const stream = status.stream;
    if (stream === null || !stats || !canvas.current) return;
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
      stats,
    );
    function fail(message: string) {
      if (stream === null) return;
      if (!active) return;
      setVideoError(message);
      void request({ type: "videoFailed", stream }).catch((e) => {
        if (active) setError(String(e));
      });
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
  }, [status.stream, stats]);

  const idle = isIdle(status);

  return {
    status,
    settings,
    canvas,
    stats,
    idle,
    live: status.attached && status.stream !== null,
    starting: starting || !idle,
    pending,
    error: error || status.error || videoError,
    setError,
    dispatch,
    connect: () => dispatch({ type: "startReceiver" }),
  };
}
