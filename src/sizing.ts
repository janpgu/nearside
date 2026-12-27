import { invoke } from "@tauri-apps/api/core";
import { area } from "./bridge";

export interface Display {
  width: number;
  height: number;
  key: string;
}
export interface Monitor {
  id: string;
  ppi: number | null;
}

// Apple's rectangular screen dimensions, independent of how AirPlay scales them.
// https://support.apple.com/en-us/148588
const outer = 1398 / 2034;
const inner = 1878 / 2670;

export function duoScreen({
  width,
  height,
}: Pick<Display, "width" | "height">) {
  const ratio = Math.min(width, height) / Math.max(width, height);
  if (Math.abs(ratio - outer) <= 0.006) return "outer";
  if (Math.abs(ratio - inner) <= 0.006) return "inner";
  return null;
}

export function inches(profile: string, display: Display) {
  const chosen = profile === "duo" ? duoScreen(display) : profile;
  if (chosen === "outer") return 5.36;
  if (chosen === "inner") return 7.58;
  const value = Number(chosen);
  return value >= 3 && value <= 20 ? value : null;
}

export function sizeWindow(
  stream: number,
  display: Display,
  stage: HTMLElement,
  diagonal: number | null,
  reset: boolean,
  floating = false,
) {
  const controls = area(stage.parentElement!).height - area(stage).height;
  return invoke<void>("size_window", {
    stream,
    frame: {
      width: display.width,
      height: display.height,
      controls,
      diagonal,
      ...(floating ? { floating } : {}),
    },
    reset,
  });
}

export function clearSize() {
  return invoke<void>("size_window", {
    stream: null,
    frame: null,
    reset: false,
  });
}
