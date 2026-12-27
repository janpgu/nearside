import { invoke } from "@tauri-apps/api/core";

import type { Display, Monitor } from "./sizing";

export interface Status {
  clickThrough?: boolean;
  updates?: boolean;
  recovering?: boolean;
  standby?: boolean;
  agent?: {
    launcher?: { name: string; digest: string } | null;
    remaining?: number | null;
    activity?: string | null;
    id: number;
    code: string | null;
    access: "view" | "control" | null;
    frame: {
      id: number;
      revision: number;
      width: number;
      height: number;
    } | null;
  } | null;
  display: (Display & { revision: number }) | null;
  monitor: Monitor | null;
  bundled: boolean;
  stream: number | null;
  remembered: boolean;
  profileCount?: number;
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

export const sideActions = {
  off: "Off",
  home: "Home",
  switcher: "App switcher",
  back: "Swipe from left",
  forward: "Swipe from right",
} as const;
export type SideAction = keyof typeof sideActions;

export type Input =
  | { type: "side"; point: Point; action: Exclude<SideAction, "off"> }
  | { type: "down" | "move"; point: Point }
  | { type: "up" | "leave" }
  | { type: "swipe"; point: Point; right: boolean }
  | { type: "wheel"; point: Point; down: boolean }
  | { type: "key"; code: string; shift: boolean; alt?: "left" | "right" }
  | { type: "edit"; paste: boolean }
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
  | { type: "edge"; side: "left" | "right"; token: number; revision: number }
  | { type: "videoFailed"; stream: number }
  | { type: "volume"; stream: number; percent: number }
  | { type: "attach"; area: Area }
  | {
      type: "detach" | "blur" | "pause" | "disable" | "stopReceiver" | "forget";
    }
  | { type: "bluetooth"; start: boolean }
  | { type: "enable"; ticket: number; settings: Settings }
  | { type: "forgetDevice"; ticket: number }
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
