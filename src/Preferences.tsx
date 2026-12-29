import { useState, useEffect, type RefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { X } from "lucide-react";
import type { RecordingOptions } from "./recordOptions";
import { ShortcutSettings, type useShortcuts } from "./Shortcuts";
import { OutputPicker } from "./AudioControls";

import { sideActions, type SideAction } from "./bridge";

function sideAction(value: unknown): SideAction {
  return typeof value === "string" && Object.hasOwn(sideActions, value)
    ? (value as SideAction)
    : "off";
}

const key = "nearside.gestures";
export interface Gestures {
  windowsPaste: boolean;
  pasteLayout: string;
  speed: number;
  reverse: boolean;
  swipe: boolean;
  back: SideAction;
  forward: SideAction;
}
const defaults: Gestures = {
  windowsPaste: false,
  pasteLayout: "",
  speed: 1,
  reverse: false,
  swipe: true,
  back: "off",
  forward: "off",
};

function load(): Gestures {
  try {
    const saved = JSON.parse(localStorage.getItem(key) ?? "null") as Record<
      string,
      unknown
    > | null;
    if (
      saved &&
      typeof saved.speed === "number" &&
      [0.5, 1, 1.5].includes(saved.speed) &&
      typeof saved.reverse === "boolean" &&
      typeof saved.swipe === "boolean"
    )
      return {
        windowsPaste: saved.windowsPaste === true,
        pasteLayout:
          typeof saved.pasteLayout === "string" &&
          /^(us|[a-f0-9]{64})$/.test(saved.pasteLayout)
            ? saved.pasteLayout
            : "",
        speed: saved.speed,
        reverse: saved.reverse,
        swipe: saved.swipe,
        back: sideAction(saved.back),
        forward: sideAction(saved.forward),
      };
  } catch {
    // The WebView can deny local storage.
  }
  return defaults;
}

export function useGestures() {
  const [values, set] = useState(load);
  const [problem, setProblem] = useState("");
  function change(patch: Partial<Gestures>) {
    const next = { ...values, ...patch };
    set(next);
    try {
      localStorage.setItem(key, JSON.stringify(next));
      setProblem("");
    } catch {
      setProblem("These changes will last until Nearside closes.");
    }
  }
  return { values, change, problem };
}

function PasteLayout({
  value,
  change,
}: {
  value: string;
  change: (layout: string) => void;
}) {
  const [layouts, setLayouts] = useState<[string, string][] | null>(null);
  function refresh() {
    void invoke<[string, string][]>("keyboard_layouts").then(
      (choices) => setLayouts(choices ?? []),
      () => setLayouts([]),
    );
  }
  useEffect(refresh, []);
  return (
    <label>
      Paste layout
      <select
        aria-label="Paste layout"
        value={value}
        onFocus={refresh}
        onChange={(e) => change(e.target.value)}
      >
        <option value="">Automatic (Windows)</option>
        <option value="us">US (built-in)</option>
        {layouts?.map(([id, name]) => (
          <option key={id} value={id}>
            {name}
          </option>
        ))}
        {value && value !== "us" && !layouts?.some(([id]) => id === value) && (
          <option value={value} disabled>
            {layouts ? "Layout unavailable" : "Loading…"}
          </option>
        )}
      </select>
    </label>
  );
}

export function Preferences({
  panel,
  live,
  gestures,
  shortcuts,
  recording,
  changeRecording,
  restoreFocus,
}: {
  panel: RefObject<HTMLDialogElement | null>;
  live: boolean;
  shortcuts: ReturnType<typeof useShortcuts>;
  gestures: ReturnType<typeof useGestures>;
  recording: RecordingOptions;
  changeRecording: (next: RecordingOptions) => void;
  restoreFocus: () => void;
}) {
  const { values, change, problem } = gestures;
  return (
    <dialog
      ref={panel}
      className="preferences"
      aria-label="Preferences"
      onClose={restoreFocus}
    >
      <div className="size-title">
        <strong>Preferences</strong>
        <button
          className="icon"
          aria-label="Close preferences"
          onClick={() => panel.current?.close()}
        >
          <X />
        </button>
      </div>
      <h2>Connection</h2>
      <section>
        <ConnectionSetting
          name="standby"
          label="Keep AirPlay ready in the tray"
        />
        <ConnectionSetting
          name="recovery"
          label="Try to reconnect for 90 seconds"
        />
        <ConnectionSetting
          name="notifications"
          label="Notify me in the background"
        />
      </section>
      <p>
        Standby advertises Nearside on your network while the app runs. Use it
        on trusted networks only. Stop receiver pauses it until you connect or
        restart. Standby takes priority over timed retries.
      </p>
      <h2>Mirror keyboard</h2>
      <section>
        <label>
          <input
            type="checkbox"
            checked={values.windowsPaste}
            onChange={(e) => change({ windowsPaste: e.target.checked })}
          />
          Use Ctrl+V to type Windows text on the phone
        </label>
        {values.windowsPaste && (
          <PasteLayout
            value={values.pasteLayout}
            change={(pasteLayout) => change({ pasteLayout })}
          />
        )}
      </section>
      <p>
        Automatic follows the active Windows layout. Choose a different layout
        if the phone’s hardware keyboard uses one. Paste up to 128 characters on
        one line. Ctrl+Shift+V pastes from the phone when enabled.
      </p>
      <h2>Mouse and trackpad</h2>
      <section>
        <label>
          Scroll speed
          <select
            value={values.speed}
            onChange={(event) => change({ speed: Number(event.target.value) })}
          >
            <option value="0.5">Slower</option>
            <option value="1">Standard</option>
            <option value="1.5">Faster</option>
          </select>
        </label>
        <label>
          <input
            type="checkbox"
            checked={values.reverse}
            onChange={(e) => change({ reverse: e.target.checked })}
          />
          Reverse vertical scrolling
        </label>
        <label>
          <input
            type="checkbox"
            checked={values.swipe}
            onChange={(e) => change({ swipe: e.target.checked })}
          />
          Two-finger horizontal swipes
        </label>
        {(["back", "forward"] as const).map((button) => (
          <label key={button}>
            {button === "back" ? "Mouse back" : "Mouse forward"}
            <select
              value={values[button]}
              onChange={(event) =>
                change({ [button]: sideAction(event.target.value) })
              }
            >
              {Object.entries(sideActions).map(([id, label]) => (
                <option key={id} value={id}>
                  {label}
                </option>
              ))}
            </select>
          </label>
        ))}
      </section>
      <p>Speed applies to Precise and Pointer. Swipe in Precise or Zoom tap.</p>
      {problem && <p role="alert">{problem}</p>}
      <ShortcutSettings shortcuts={shortcuts} />
      <h2>Recording</h2>
      <section>
        <label>
          Format
          <select
            value={recording.format}
            onChange={(event) =>
              changeRecording({
                ...recording,
                format: event.target.value === "mp4" ? "mp4" : "webm",
              })
            }
          >
            <option value="webm">WebM</option>
            <option value="mp4">MP4</option>
          </select>
        </label>
        <label>
          Quality
          <select
            value={recording.quality}
            onChange={(event) =>
              changeRecording({
                ...recording,
                quality: event.target.value as RecordingOptions["quality"],
              })
            }
          >
            <option value="compact">Compact · 2 Mbps</option>
            <option value="standard">Standard · 6 Mbps</option>
            <option value="high">High · 12 Mbps</option>
          </select>
        </label>
        <label>
          <input
            type="checkbox"
            checked={recording.audio}
            onChange={(e) =>
              changeRecording({ ...recording, audio: e.target.checked })
            }
          />
          Include mirror audio
        </label>
      </section>
      <p>
        Applies to new recordings until you quit. Audio follows mirror playback.
      </p>
      <h2>Sound</h2>
      <section>
        <OutputPicker live={live} />
      </section>
    </dialog>
  );
}

function ConnectionSetting({
  name,
  label,
}: {
  name: "notifications" | "recovery" | "standby";
  label: string;
}) {
  const [saving, setSaving] = useState(false);
  const [enabled, setEnabled] = useState<boolean>();
  const [problem, setProblem] = useState("");
  useEffect(() => {
    void invoke<boolean>(name + "_enabled")
      .then(setEnabled)
      .catch((e) => setProblem(String(e)));
  }, [name]);
  async function save(next: boolean) {
    setSaving(true);
    try {
      await invoke("set_" + name, { enabled: next });
      setEnabled(next);
      setProblem("");
    } catch (e) {
      setProblem(String(e));
    } finally {
      setSaving(false);
    }
  }
  return (
    <>
      <label>
        <input
          type="checkbox"
          checked={enabled ?? false}
          disabled={saving || enabled === undefined}
          onChange={(event) => void save(event.target.checked)}
        />
        {label}
      </label>
      {problem && <p role="alert">{problem}</p>}
    </>
  );
}
