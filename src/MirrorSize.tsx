import {
  useEffect,
  useEffectEvent,
  useRef,
  useState,
  type RefObject,
} from "react";
import { Ruler, X } from "lucide-react";
import { area } from "./bridge";
import {
  duoScreen,
  inches,
  sizeWindow,
  type Display,
  type Monitor,
} from "./sizing";

const presets = [
  ["fit", "Fit desktop"],
  ["duo", "iPhone Duo · Auto"],
  ["outer", "Duo · Outer (5.36″)"],
  ["inner", "Duo · Inner (7.58″)"],
  ["8.3", "iPad mini · 8.3″"],
  ["8.5", "iPad mini · 8.5″"],
  ["10.86", "iPad / Air · 10.86″"],
  ["11", "iPad Pro · 11″"],
  ["11.1", "iPad Pro · 11.1″"],
  ["12.9", "iPad Pro / Air · 12.9″"],
  ["13", "iPad Pro · 13″"],
  ["custom", "Other screen…"],
];

interface Props {
  floating?: boolean;
  fullscreen?: boolean;
  layout: "standard" | "borderless" | "agent";
  stream: number;
  display: Display;
  monitor: Monitor;
  stage: RefObject<HTMLDivElement | null>;
  onError: (message: string) => void;
  pause: () => void;
}

function readPreference(key: string) {
  try {
    return localStorage.getItem(key);
  } catch {
    // WebView storage may be disabled. Sizing still works for this session.
    return null;
  }
}

export function MirrorSize({
  fullscreen,
  floating,
  layout,
  stream,
  display,
  monitor,
  stage,
  onError,
  pause,
}: Props) {
  const screenKey = "screen:" + display.key;
  const monitorKey = "density:" + monitor.id;
  const [profile, setProfile] = useState(
    () => readPreference(screenKey) ?? (duoScreen(display) ? "duo" : "fit"),
  );
  const [density, setDensity] = useState(() => {
    const saved = Number(readPreference(monitorKey));
    return saved >= 30 && saved <= 600 ? saved : (monitor.ppi ?? 96);
  });
  const [selection, setSelection] = useState(profile);
  const [custom, setCustom] = useState("");
  const [ppi, setPpi] = useState(density);
  const [percent, setPercent] = useState<number>();
  const dialog = useRef<HTMLDialogElement>(null);
  const diagonal = inches(profile, display);
  const pixels = diagonal && diagonal * density;
  const { width, height } = display;
  const dpr = window.devicePixelRatio;

  function apply(reset: boolean, size = pixels) {
    if (!stage.current) return;
    void sizeWindow(
      stream,
      display,
      stage.current,
      size,
      reset,
      floating,
    ).catch((e: unknown) => onError(String(e)));
  }
  const autoSize = useEffectEvent(() => apply(false));
  useEffect(() => {
    if (!fullscreen) autoSize();
  }, [stream, width, height, dpr, layout, floating, fullscreen]);

  useEffect(() => {
    const el = stage.current;
    if (fullscreen || floating || !el || !pixels) return;
    const update = () => {
      const box = area(el);
      const scale = Math.min(box.width / width, box.height / height);
      setPercent(
        Math.round(((scale * Math.hypot(width, height)) / pixels) * 100),
      );
    };
    const observer = new ResizeObserver(update);
    observer.observe(el);
    update();
    return () => observer.disconnect();
  }, [width, height, pixels, stage, dpr, floating, fullscreen]);

  function open() {
    pause();
    const known = presets.some(([key]) => key === profile);
    setSelection(known ? profile : "custom");
    setCustom(known ? "" : profile);
    setPpi(density);
    dialog.current?.showModal();
  }
  function save() {
    const value = selection === "custom" ? custom : selection;
    setProfile(value);
    setDensity(ppi);
    try {
      localStorage.setItem(screenKey, value);
      localStorage.setItem(monitorKey, String(ppi));
    } catch {
      onError("Could not save display settings for next time.");
    }
    const size = inches(value, display);
    apply(true, size && size * ppi);
    dialog.current?.close();
  }
  const mm = ppi / dpr > 400 ? 6 : ppi / dpr > 200 ? 10 : 20;
  if (floating || fullscreen) return null;
  const side = duoScreen(display);
  const label = profile === "duo" && side ? "Duo · " + side : "Mirror";
  return (
    <>
      <div className="size-actions">
        {pixels ? (
          <button
            className="subtle reset-size"
            title={label + " · " + percent + "% · Reset to actual size"}
            aria-label="Reset to physical size"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => apply(true)}
          >
            {percent !== undefined && <span>{percent}%</span>} 1:1
          </button>
        ) : null}
        <button
          className="subtle size-options"
          title="Screen size and monitor calibration"
          aria-label="Screen size"
          onClick={open}
        >
          <Ruler />
          {!pixels && <span>Size</span>}
        </button>
      </div>
      <dialog
        className="size-dialog"
        ref={dialog}
        aria-label="Screen size"
        onClose={() => stage.current?.focus({ preventScroll: true })}
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            save();
          }}
        >
          <div className="size-title">
            <strong>Screen size</strong>
            <button
              type="button"
              className="subtle"
              aria-label="Close screen size"
              onClick={() => dialog.current?.close()}
            >
              <X />
            </button>
          </div>
          <label>
            Device display
            <select
              value={selection}
              onChange={(e) => setSelection(e.target.value)}
            >
              {presets.map(([value, name]) => (
                <option key={value} value={value}>
                  {name}
                </option>
              ))}
            </select>
          </label>
          {selection === "custom" && (
            <label>
              Diagonal in inches
              <input
                required
                type="number"
                step="0.01"
                min="3"
                max="20"
                placeholder="6.3"
                value={custom}
                onChange={(e) => setCustom(e.target.value)}
              />
            </label>
          )}
          {selection === "duo" && (
            <p>
              {side
                ? "Using the " +
                  side +
                  " display. Switches with the AirPlay picture."
                : "Select Inner or Outer if AirPlay is padding the picture."}
            </p>
          )}
          <label>
            Monitor · {ppi} ppi
            <input
              aria-label="Monitor pixels per inch"
              type="range"
              min="30"
              max="600"
              value={ppi}
              onChange={(e) => setPpi(Number(e.target.value))}
            />
          </label>
          <div
            className="measure-line"
            style={{ width: (mm * ppi) / 25.4 / dpr }}
          />
          <p>Use a ruler. Adjust the slider until the line measures {mm} mm.</p>
          <button type="submit" className="primary">
            Apply size
          </button>
        </form>
      </dialog>
    </>
  );
}
