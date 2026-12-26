import { invoke } from "@tauri-apps/api/core";

import type { Display, Monitor } from "./sizing";

export interface Status {
  display: (Display & { revision: number }) | null;
  monitor: Monitor | null;
  bundled: boolean;
  stream: number | null;
  remembered: boolean;
  savedSettings: Settings | null;
  activeSettings: Settings | null;
  receiverPin: string | null;
  attached: boolean;
  layoutPending: boolean;
  bluetooth: boolean;
  connection: string;
  sentMode: Settings["mode"] | null;
  available: [
    mouse: boolean,
    touch: boolean,
    consumer: boolean,
    keyboard: boolean,
    absolute: boolean,
  ];
  ticket: number;
  token: number | null;
  error: string | null;
}

export interface Settings {
  orientation: "portrait" | "topLeft" | "topRight" | "upsideDown";
  ratio: "full" | "tall" | "wide" | "classic";
  mode: "touch" | "pointer" | "precise";
}

interface Point {
  x: number;
  y: number;
}
interface Area extends Point {
  width: number;
  height: number;
}

export type PasteKey = "keyboard" | "consumer";

export type Input =
  | { type: "down" | "move"; point: Point }
  | { type: "up" | "leave" }
  | { type: "wheel"; point: Point; down: boolean }
  | { type: "key"; code: string; shift: boolean }
  | { type: "edit"; paste: boolean }
  | { type: "pasteKey"; key: PasteKey }
  | { type: "home"; twice: boolean };

export type Request =
  | {
      type: "picture";
      stream: number;
      inner: boolean;
      width: number;
      height: number;
    }
  | { type: "layout"; revision?: number; area: Area; viewport: Area }
  | { type: "attach"; area: Area }
  | { type: "detach" | "pause" | "disable" | "stopReceiver" | "forget" }
  | { type: "bluetooth"; start: boolean }
  | { type: "enable"; ticket: number; settings: Settings }
  | { type: "reverse"; ticket: number }
  | { type: "configure"; ticket: number; token: number; settings: Settings }
  | { type: "input"; revision?: number; token: number; input: Input };

export const getStatus = () => invoke<Status>("status");
export const request = (request: Request) =>
  invoke<void>("request", { request });
export const launch = () => invoke<void>("launch");

// WebView coordinates are CSS pixels. The picture and input mapper share physical client pixels.
const px = (value: number) => Math.round(value * window.devicePixelRatio);
export const point = (event: { clientX: number; clientY: number }): Point => ({
  x: px(event.clientX),
  y: px(event.clientY),
});
export function area(element: HTMLElement): Area {
  const { left, top, right, bottom } = element.getBoundingClientRect();
  return {
    x: px(left),
    y: px(top),
    width: px(right) - px(left),
    height: px(bottom) - px(top),
  };
}

export type ShortcutTrigger = "buttons" | "keyboard";

export type ClipboardAction =
  | { type: "inspect" | "send" | "receive" | "forget" }
  | { type: "pair"; address: string }
  | { type: "confirm"; phone: string }
  | { type: "assign"; trigger: ShortcutTrigger; receive: boolean }
  | { type: "automate"; trigger: ShortcutTrigger | null };

export interface ClipboardInfo {
  addresses: string[];
  host: string;
  paired: string | null;
  candidate: string | null;
  trigger: ShortcutTrigger | null;
}

// Clipboard data and private keys never cross the WebView boundary.
export const clipboard = (token: number, action: ClipboardAction) =>
  invoke<ClipboardInfo>("clipboard", { token, action });
