import { useEffect, useRef, useState, type RefObject } from "react";
import { createPortal } from "react-dom";
import { Square, Video } from "lucide-react";
import { record } from "./recording";

export function RecordButton({
  stream,
  canvas,
  notify,
}: {
  stream: number;
  canvas: RefObject<HTMLCanvasElement | null>;
  notify: (message: string) => void;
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
          (message) => {
            recording.current = null;
            setState("ready");
            notify(message);
          },
          () => setState("saving"),
        );
        setState("recording");
      } catch (e) {
        notify(String(e));
      }
    }
  }
  return (
    <>
      <button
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
        <kbd>Video only</kbd>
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
