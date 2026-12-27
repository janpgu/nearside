import {
  useEffect,
  useRef,
  useState,
  type PointerEvent,
  type RefObject,
} from "react";
import { X } from "lucide-react";

type Point = { x: number; y: number };
export function region(a: Point, b: Point) {
  return {
    left: Math.min(a.x, b.x),
    top: Math.min(a.y, b.y),
    width: Math.abs(a.x - b.x),
    height: Math.abs(a.y - b.y),
  };
}

function position(event: PointerEvent<HTMLCanvasElement>) {
  const box = event.currentTarget.getBoundingClientRect();
  const clamp = (n: number) => Math.max(0, Math.min(1, n));
  return {
    x: clamp((event.clientX - box.left) / box.width),
    y: clamp((event.clientY - box.top) / box.height),
  };
}

export function ExtractText({
  source,
  close,
}: {
  source: RefObject<HTMLCanvasElement | null>;
  close: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const snapshot = useRef<HTMLCanvasElement>(null);
  const anchor = useRef<Point | null>(null);
  const [selection, setSelection] = useState<ReturnType<typeof region>>();
  const [busy, setBusy] = useState(false);
  const [text, setText] = useState("");
  const [error, setError] = useState("");
  const worker = useRef<Worker | null>(null);
  useEffect(() => {
    const image = snapshot.current!;
    const frame = source.current;
    dialog.current?.showModal();
    const ctx = image.getContext("2d", { alpha: false });
    if (frame && ctx) {
      image.width = frame.width;
      image.height = frame.height;
      ctx.drawImage(frame, 0, 0);
    } else setError("Cannot read the current picture.");
    return () => {
      worker.current?.terminate();
      worker.current = null;
      image.width = 0;
    };
  }, [source]);

  function read() {
    const image = snapshot.current!;
    const box = selection ?? { left: 0, top: 0, width: 1, height: 1 };
    const width = box.width * image.width,
      height = box.height * image.height;
    if (width < 8 || height < 8) {
      setError("Select a larger area.");
      return;
    }
    const crop = document.createElement("canvas");
    const scale = Math.min(2, 2400 / Math.max(width, height));
    crop.width = Math.round(width * scale);
    crop.height = Math.round(height * scale);
    const ctx = crop.getContext("2d", { alpha: false });
    if (!ctx) {
      setError("Cannot prepare the selection.");
      return;
    }
    ctx.drawImage(
      image,
      box.left * image.width,
      box.top * image.height,
      width,
      height,
      0,
      0,
      crop.width,
      crop.height,
    );
    setBusy(true);
    setError("");
    function finish(result: string | null) {
      worker.current?.terminate();
      worker.current = null;
      setBusy(false);
      if (result) setText(result);
      else
        setError(
          result === null
            ? "Offline text recognition unavailable."
            : "No text found. Try a closer selection.",
        );
    }
    crop.toBlob((blob) => {
      if (!dialog.current?.open) return;
      if (!blob) {
        finish(null);
        return;
      }
      void blob
        .arrayBuffer()
        .then((bytes) => {
          if (!dialog.current?.open) return;
          const task = new Worker(
            new URL("./recognize.worker.ts", import.meta.url),
            { type: "module" },
          );
          worker.current = task;
          task.onmessage = (e: MessageEvent<string | null>) => finish(e.data);
          task.onerror = () => finish(null);
          task.postMessage(bytes, [bytes]);
        })
        .catch(() => finish(null));
    });
  }
  return (
    <dialog
      className="extract"
      ref={dialog}
      aria-label="Extract text"
      onClose={close}
    >
      <div className="size-title">
        <strong>Extract text</strong>
        <button
          className="icon"
          aria-label="Close text extraction"
          onClick={() => dialog.current?.close()}
        >
          <X />
        </button>
      </div>
      <div className="snapshot" hidden={!!text}>
        <canvas
          ref={snapshot}
          aria-label="Frozen mirror"
          onPointerDown={(e) => {
            if (busy || !e.isPrimary || e.button !== 0) return;
            e.currentTarget.setPointerCapture(e.pointerId);
            anchor.current = position(e);
            setSelection(undefined);
          }}
          onPointerMove={(e) => {
            if (e.isPrimary && anchor.current)
              setSelection(region(anchor.current, position(e)));
          }}
          onPointerUp={(e) => {
            if (e.isPrimary) anchor.current = null;
          }}
          onPointerCancel={() => {
            anchor.current = null;
            setSelection(undefined);
          }}
        />
        {selection && (
          <i
            style={{
              left: selection.left * 100 + "%",
              top: selection.top * 100 + "%",
              width: selection.width * 100 + "%",
              height: selection.height * 100 + "%",
            }}
          />
        )}
      </div>
      {text ? (
        <textarea
          aria-label="Recognized text"
          value={text}
          onChange={(e) => setText(e.target.value)}
          spellCheck={false}
        />
      ) : (
        <p>
          Drag to select an area or read the whole picture. English and German
          are processed on this PC.
        </p>
      )}
      {error && <p role="alert">{error}</p>}
      {text ? (
        <button
          className="primary"
          onClick={async () => {
            try {
              await navigator.clipboard.writeText(text);
              dialog.current?.close();
            } catch {
              setError("Select the text above and press Ctrl+C.");
            }
          }}
        >
          Copy text
        </button>
      ) : (
        <button className="primary" disabled={busy} onClick={read}>
          {busy
            ? "Reading…"
            : selection
              ? "Read selection"
              : "Read full screen"}
        </button>
      )}
    </dialog>
  );
}
