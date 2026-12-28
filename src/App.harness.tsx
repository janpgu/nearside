import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { App } from "./App";
import type { Status } from "./bridge";

// Shared by the App.*.test.tsx files. Importing it mocks Tauri and mounts a fresh
// App root with an idle status around each test. Import it before ./App.
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

export let root: Root;
export let status: Status;
export const calls = vi.mocked(invoke);
export const button = (text: string) =>
  Array.from(document.querySelectorAll("button")).find((el) =>
    el.textContent?.includes(text),
  )!;
export function clickLabel(name: string) {
  act(() =>
    document
      .querySelector<HTMLButtonElement>(`button[aria-label="${name}"]`)!
      .click(),
  );
}
export const stage = () =>
  document.querySelector<HTMLElement>('[role="application"]')!;
export const render = async () =>
  act(async () => {
    root.render(<App />);
  });
export const tick = async () =>
  act(async () => {
    await vi.advanceTimersByTimeAsync(200);
  });
export function press(key: string, code: string, ctrlKey = false) {
  stage().dispatchEvent(
    new KeyboardEvent("keydown", { key, code, ctrlKey, bubbles: true }),
  );
}

beforeEach(() => {
  vi.useFakeTimers();
  Object.defineProperties(HTMLDialogElement.prototype, {
    showModal: {
      configurable: true,
      value(this: HTMLDialogElement) {
        this.open = true;
      },
    },
    close: {
      configurable: true,
      value(this: HTMLDialogElement) {
        this.open = false;
        this.dispatchEvent(new Event("close"));
      },
    },
  });
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      disconnect() {}
    },
  );
  vi.stubGlobal("devicePixelRatio", 1.5);
  document.body.innerHTML = '<div id="root"></div>';
  root = createRoot(document.querySelector("#root")!);
  status = {
    clickThrough: false,
    updates: false,
    recovering: false,
    standby: false,
    agent: null,
    profileCount: 0,
    stream: null,
    display: null,
    monitor: null,
    remembered: false,
    activeSettings: null,
    savedSettings: null,
    receiverPin: null,
    attached: false,
    layoutPending: false,
    bluetooth: false,
    connection: "",
    sentMode: null,
    available: [false, false, false, false, false],
    token: null,
    ticket: 1,
    error: null,
  };
  calls.mockImplementation(async (command) =>
    command === "status" ? structuredClone(status) : undefined,
  );
});

afterEach(() => {
  act(() => root.unmount());
  vi.clearAllMocks();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

export async function liveMirror() {
  status.attached = true;
  status.stream = 12;
  status.token = 8;
  status.available = [true, true, true, true, true];
  vi.stubGlobal(
    "VideoDecoder",
    class {
      close() {}
    },
  );
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(
    {} as CanvasRenderingContext2D,
  );
  await render();
  calls.mockClear();
}
