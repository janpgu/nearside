import { useMemo, useCallback, useEffect, useRef, useState } from "react";
import {
  getStatus,
  launch,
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

const external: Settings = { ...initial, mode: "touch" };

export function useConnection() {
  const [status, setStatus] = useState(empty);
  const stats = useMemo(
    () => (status.stream === null ? null : new FrameStats()),
    [status.stream],
  );
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState("");
  const [pending, setPending] = useState(false);
  const stopVideo = useRef<(() => void) | null>(null);
  const canvas = useRef<HTMLCanvasElement>(null);

  const settings =
    status.activeSettings ??
    status.savedSettings ??
    (status.bundled ? initial : external);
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
    if (command.type === "bluetooth") setPending(true);
    void request(command)
      .then(() => stop?.())
      .catch((e: unknown) => {
        setPending(false);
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
          // An external UxPlay window has no saved phone identity. Keep its
          // chosen mode through Esc only for the lifetime of that attachment.
          if (!next.bundled && next.ticket === previous.ticket) {
            next.savedSettings =
              previous.activeSettings ?? previous.savedSettings;
          }
          // Status is a small, ordered JSON snapshot from Rust. Keep object
          // references stable when a poll reports no change.
          const snapshot = JSON.stringify(next);
          // Layout retries depend on each poll until Windows accepts the bounds.
          if (next.layoutPending || snapshot !== lastSnapshot) {
            lastSnapshot = snapshot;
            setStatus(next);
          }
          if (next.receiverPin || next.stream !== null || next.error)
            setStarting(false);
          if (next.bluetooth !== previous.bluetooth || next.error)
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
      setError(message);
      void request({ type: "videoFailed", stream }).catch((e) =>
        setError(String(e)),
      );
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

  function connect() {
    setError("");
    setStarting(status.bundled);
    void launch().catch((e: unknown) => {
      setStarting(false);
      setError(String(e));
    });
  }

  return {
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
  };
}
