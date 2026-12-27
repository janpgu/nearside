import { useRef, type ReactNode } from "react";
import {
  MousePointer2,
  PictureInPicture2,
  Ellipsis,
  Minimize2,
  Maximize,
  Pin,
  X,
} from "lucide-react";
import { invoke } from "@tauri-apps/api/core";

export interface WindowMode {
  compact: boolean;
  pinned: boolean;
  floating?: boolean;
  fullscreen?: boolean;
}

export const standardWindow: WindowMode = { compact: false, pinned: false };

export function borderless(mode: WindowMode): WindowMode {
  return mode.floating || mode.fullscreen
    ? standardWindow
    : { ...mode, compact: !mode.compact };
}

export function pictureInPicture(mode: WindowMode): WindowMode {
  return mode.floating
    ? standardWindow
    : { compact: true, pinned: true, floating: true };
}

export function setWindowMode(mode: WindowMode) {
  return invoke<void>("mirror_window", {
    compact: mode.compact,
    pinned: mode.pinned,
    ...(mode.fullscreen && { fullscreen: true }),
  });
}

interface Props {
  mode: WindowMode;
  agent?: boolean;
  shortcuts: { borderless: string; floating: string };
  notify: (message: string) => void;
  change: (mode: WindowMode) => void;
  pause: () => void;
  restoreFocus: () => void;
  onError: (message: string) => void;
  children?: ReactNode;
}

export function MirrorTools({
  mode,
  agent,
  shortcuts,
  notify,
  change,
  pause,
  restoreFocus,
  onError,
  children,
}: Props) {
  const panel = useRef<HTMLDialogElement>(null);
  return (
    <>
      {mode.compact && !mode.fullscreen && (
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
        />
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
              aria-pressed={!!mode.floating}
              onClick={() => {
                panel.current?.close();
                change(pictureInPicture(mode));
              }}
            >
              <PictureInPicture2 />
              {mode.floating ? "Exit picture in picture" : "Picture in picture"}
              {shortcuts.floating && <kbd>{shortcuts.floating}</kbd>}
            </button>
            {mode.floating && !agent && (
              <button
                onClick={() => {
                  panel.current?.close();
                  void invoke("click_through")
                    .then(() =>
                      notify(
                        "Click-through on. Click Nearside in the tray to interact again.",
                      ),
                    )
                    .catch((e) => onError(String(e)));
                }}
              >
                <MousePointer2 /> Click through
              </button>
            )}
            <button
              aria-pressed={!!mode.fullscreen}
              onClick={() => {
                panel.current?.close();
                change(
                  mode.fullscreen
                    ? standardWindow
                    : { compact: true, pinned: false, fullscreen: true },
                );
              }}
            >
              <Maximize />
              {mode.fullscreen ? "Exit full screen" : "Full screen"}
            </button>
            <button
              disabled={mode.fullscreen}
              aria-pressed={mode.compact && !mode.fullscreen}
              onClick={() => {
                panel.current?.close();
                change(borderless(mode));
              }}
            >
              <Minimize2 />
              Borderless
              {shortcuts.borderless && <kbd>{shortcuts.borderless}</kbd>}
            </button>
            <button
              role="switch"
              disabled={mode.fullscreen}
              aria-checked={mode.pinned}
              onClick={() =>
                change({ compact: mode.compact, pinned: !mode.pinned })
              }
            >
              <Pin />
              Always on top
              <i />
            </button>
          </div>
          {mode.floating && !agent && (
            <p>
              Click through turns off control. Click the Nearside tray icon to
              interact again.
            </p>
          )}
          {children}
          <p>
            In borderless mode, hover at the top or bottom edge to show
            controls. Drag the grip to move the mirror.
          </p>
        </div>
      </dialog>
    </>
  );
}
