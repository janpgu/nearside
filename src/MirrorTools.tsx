import { useRef, type ReactNode } from "react";
import { Ellipsis, GripHorizontal, Minimize2, Pin, X } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";

export interface WindowMode {
  compact: boolean;
  pinned: boolean;
}

export const standardWindow: WindowMode = { compact: false, pinned: false };

export function setWindowMode(mode: WindowMode) {
  return invoke<void>("mirror_window", { ...mode });
}

interface Props {
  mode: WindowMode;
  change: (mode: WindowMode) => void;
  pause: () => void;
  restoreFocus: () => void;
  onError: (message: string) => void;
  children?: ReactNode;
}

export function MirrorTools({
  mode,
  change,
  pause,
  restoreFocus,
  onError,
  children,
}: Props) {
  const panel = useRef<HTMLDialogElement>(null);
  return (
    <>
      {mode.compact && (
        <button
          className="icon grab"
          title="Drag mirror"
          aria-label="Drag mirror"
          onMouseDown={(e) => {
            if (e.button !== 0) return;
            e.preventDefault();
            pause();
            void invoke("drag_mirror").catch((e) => onError(String(e)));
          }}
        >
          <GripHorizontal />
        </button>
      )}
      <button
        className="icon tools-button"
        title="Mirror tools"
        aria-label="Mirror tools"
        aria-haspopup="dialog"
        onClick={() => {
          pause();
          panel.current?.showModal();
        }}
      >
        {mode.pinned ? <Pin className="pinned" /> : <Ellipsis />}
      </button>
      <dialog ref={panel} aria-label="Mirror tools" onClose={restoreFocus}>
        <div className="tools">
          <div className="size-title">
            <strong>Mirror tools</strong>
            <button
              className="icon"
              aria-label="Close mirror tools"
              onClick={() => panel.current?.close()}
            >
              <X />
            </button>
          </div>
          <div className="tool-group">
            <button
              aria-pressed={mode.compact}
              onClick={() => {
                panel.current?.close();
                change({ ...mode, compact: !mode.compact });
              }}
            >
              <Minimize2 />
              Borderless<kbd>F11</kbd>
            </button>
            <button
              role="switch"
              aria-checked={mode.pinned}
              onClick={() => change({ ...mode, pinned: !mode.pinned })}
            >
              <Pin />
              Always on top
              <i />
            </button>
          </div>
          {children}
          <p>
            In borderless mode, move to the top or bottom to show controls. Drag
            the top grip to move.
          </p>
        </div>
      </dialog>
    </>
  );
}
