import { useEffect, useRef, useState, type RefObject } from "react";
import { createPortal } from "react-dom";
import { Square, Video } from "lucide-react";
import { reason } from "./recordAudio";
import type { RecordingOptions } from "./recordOptions";
import type { FrameStats } from "./video";
import { record, type RecordingDone } from "./recording";

export function RecordButton({
  stream,
  stats,
  canvas,
  ref,
  notify,
  options,
}: {
  ref?: RefObject<HTMLButtonElement | null>;
  stream: number;
  stats: FrameStats | null;
  options: RecordingOptions;
  canvas: RefObject<HTMLCanvasElement | null>;
  notify: RecordingDone;
}) {
  const recording = useRef<(() => void) | null>(null);
  const [state, setState] = useState<"ready" | "recording" | "saving">("ready");
  useEffect(
    () => () => {
      recording.current?.();
    },
    [],
  );
  function toggle() {
    if (recording.current) {
      recording.current();
    } else if (canvas.current) {
      try {
        recording.current = record(
          canvas.current,
          stream,
          (message, outcome) => {
            recording.current = null;
            setState("ready");
            notify(message, outcome);
          },
          () => setState("saving"),
          undefined,
          options,
          stats,
        );
        setState("recording");
      } catch (e) {
        notify(reason(e), "failed");
      }
    }
  }
  return (
    <>
      <button
        ref={ref}
        disabled={state === "saving"}
        onClick={(e) => {
          e.currentTarget.closest("dialog")?.close();
          toggle();
        }}
      >
        <Video />
        {state === "ready"
          ? "Record screen"
          : state === "saving"
            ? "Saving…"
            : "Stop recording"}
        <kbd>
          {options.format.toUpperCase()}
          {options.audio ? " + audio" : ""}
        </kbd>
      </button>
      {state !== "ready" &&
        createPortal(
          <button
            className="recording"
            disabled={state === "saving"}
            onMouseDown={(e) => e.preventDefault()}
            onClick={toggle}
            aria-label="Stop recording"
          >
            <Square />
            {state === "recording" ? "Stop" : "Saving…"}
          </button>,
          document.body,
        )}
    </>
  );
}
