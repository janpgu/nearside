// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { App } from "./App";
import type { Status } from "./bridge";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

let root: Root;
let status: Status;
const calls = vi.mocked(invoke);
const button = (text: string) =>
  Array.from(document.querySelectorAll("button")).find((el) =>
    el.textContent?.includes(text),
  )!;
function clickLabel(name: string) {
  act(() =>
    document
      .querySelector<HTMLButtonElement>(`button[aria-label="${name}"]`)!
      .click(),
  );
}
const stage = () =>
  document.querySelector<HTMLElement>('[role="application"]')!;
const render = async () =>
  act(async () => {
    root.render(<App />);
  });
const tick = async () =>
  act(async () => {
    await vi.advanceTimersByTimeAsync(200);
  });
function press(key: string, code: string, ctrlKey = false) {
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
    bundled: false,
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

it("requires a mirror and a matching report before offering control", async () => {
  await render();
  expect(button("Enable input").disabled).toBe(true);
  status.attached = true;
  status.bluetooth = true;
  status.available[3] = true;
  await tick();
  expect(button("Enable input").disabled).toBe(true);
  status.available[1] = true;
  await tick();
  expect(button("Enable input").disabled).toBe(false);
  button("Enable input").click();
  expect(calls).toHaveBeenCalledWith("request", {
    request: {
      type: "enable",
      ticket: 1,
      settings: { ratio: "full", orientation: "portrait", mode: "touch" },
    },
  });
});

it("keeps local shortcuts local and stops on Esc", async () => {
  status.attached = true;
  status.bluetooth = true;
  status.available = [true, true, true, true, false];
  await render();
  press("a", "KeyA");
  expect(calls).not.toHaveBeenCalledWith("request", expect.anything());
  status.token = 3;
  await tick();
  expect(document.activeElement).toBe(stage());
  press("c", "KeyC", true);
  expect(calls).not.toHaveBeenCalledWith("request", expect.anything());
  press("a", "KeyA");
  expect(calls).toHaveBeenCalledWith("request", {
    request: {
      type: "input",
      token: 3,
      input: { type: "key", code: "KeyA", shift: false },
    },
  });
  press("Escape", "Escape");
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "disable" },
  });
  status.token = null;
  await tick();
  calls.mockClear();
  act(() => {
    window.dispatchEvent(new Event("focus"));
  });
  press("b", "KeyB");
  expect(calls).not.toHaveBeenCalled();
  expect(button("Enable input").getAttribute("aria-checked")).toBe("false");
});

it("pauses on blur and sends the activating click before the next status poll", async () => {
  status.attached = true;
  status.bluetooth = true;
  status.available = [true, true, true, true, false];
  status.token = 4;
  await render();
  act(() => {
    window.dispatchEvent(new Event("blur"));
  });
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "pause" },
  });
  expect(document.body.textContent).toContain("Input paused");
  expect(button("Disable input").getAttribute("aria-checked")).toBe("true");
  calls.mockClear();
  press("a", "KeyA");
  stage().dispatchEvent(new WheelEvent("wheel", { deltaY: 30, bubbles: true }));
  expect(calls).not.toHaveBeenCalled();
  stage().setPointerCapture = vi.fn();
  const event = {
    clientX: 40,
    clientY: 120,
    isPrimary: true,
    button: 0,
    bubbles: true,
  };
  act(() => {
    window.dispatchEvent(new Event("focus"));
    stage().dispatchEvent(new PointerEvent("pointerdown", event));
    stage().dispatchEvent(new PointerEvent("pointerup", event));
  });
  expect(calls.mock.calls).toEqual([
    [
      "request",
      {
        request: {
          type: "input",
          token: 4,
          input: { type: "down", point: { x: 60, y: 180 } },
        },
      },
    ],
    [
      "request",
      { request: { type: "input", token: 4, input: { type: "up" } } },
    ],
  ]);
  expect(document.body.textContent).toContain("Input active");
  press("b", "KeyB");
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: {
      type: "input",
      token: 4,
      input: { type: "key", code: "KeyB", shift: false },
    },
  });
});

it("shows which input method the current display actually uses", async () => {
  status.bundled = true;
  status.attached = true;
  status.bluetooth = true;
  status.available = [true, true, true, true, false];
  status.token = 4;
  status.activeSettings = {
    ratio: "full",
    orientation: "portrait",
    mode: "touch",
  };
  await render();
  expect(document.querySelector(".keys")?.textContent).toBe("Zoom tap");
  status.activeSettings = {
    ratio: "full",
    orientation: "topRight",
    mode: "pointer",
  };
  status.ticket++;
  await tick();
  expect(document.querySelector(".keys")?.textContent).toBe("Pointer");
  expect(document.querySelector('[aria-label="Keyboard on"]')).toBeTruthy();
});

it("never restores a session lost while paused", async () => {
  status.attached = true;
  status.bluetooth = true;
  status.token = 8;
  await render();
  act(() => {
    window.dispatchEvent(new Event("blur"));
  });
  status.token = null;
  status.bluetooth = false;
  await tick();
  calls.mockClear();
  act(() => {
    window.dispatchEvent(new Event("focus"));
  });
  press("a", "KeyA");
  expect(calls).not.toHaveBeenCalled();
  expect(button("Enable input").disabled).toBe(true);
});

it("uses physical pixels for the DWM destination and click", async () => {
  await render();
  stage().getBoundingClientRect = () => new DOMRect(0, 58, 580, 600);
  button("Attach UxPlay").click();
  expect(calls).toHaveBeenCalledWith("request", {
    request: { type: "attach", area: { x: 0, y: 87, width: 870, height: 900 } },
  });
  status.attached = true;
  status.token = 7;
  await tick();
  stage().setPointerCapture = vi.fn();
  stage().dispatchEvent(
    new PointerEvent("pointerdown", {
      clientX: 24,
      clientY: 100,
      isPrimary: true,
      button: 0,
      bubbles: true,
    }),
  );
  expect(calls).toHaveBeenCalledWith("request", {
    request: {
      type: "input",
      token: 7,
      input: { type: "down", point: { x: 36, y: 150 } },
    },
  });
});

it("starts the packaged receiver without asking for an executable path", async () => {
  status.bundled = true;
  await render();
  act(() => button("Connect iPhone").click());
  expect(calls).toHaveBeenLastCalledWith("launch");
  expect(document.body.textContent).not.toContain("Start UxPlay…");
});

it("keeps the receiver code across retries, hides it on attach and clears it on exit", async () => {
  status.bundled = true;
  status.receiverPin = "0042";
  await render();
  expect(stage().querySelector("output")?.textContent).toBe("0042");
  expect(button("Connect iPhone")).toBeUndefined();
  status.error = "Start Screen Mirroring first.";
  await tick();
  expect(stage().querySelector("output")?.textContent).toBe("0042");
  status.attached = true;
  await tick();
  expect(document.body.textContent).not.toContain("0042");
  status.attached = false;
  await tick();
  button("Stop receiver").click();
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "stopReceiver" },
  });
  status.receiverPin = null;
  status.error = "Receiver stopped. Start it again.";
  await tick();
  expect(button("Connect iPhone")).toBeDefined();
  expect(document.body.textContent).not.toContain("0042");
  expect(document.body.textContent).toContain(status.error);
});

it("offers one connection action and lets the user forget saved control", async () => {
  status.bundled = true;
  status.remembered = true;
  await render();
  expect(button("Attach UxPlay")).toBeUndefined();
  expect(button("Start Bluetooth")).toBeUndefined();
  expect(button("Enable input")).toBeUndefined();
  clickLabel("Connection help");
  expect(document.querySelector("dialog[open]")).toBeTruthy();
  act(() => button("Forget control").click());
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "forget" },
  });
});

it("shows the first decoded picture without attaching or sending input", async () => {
  status.bundled = true;
  status.stream = 11;
  status.receiverPin = "1234";
  status.bluetooth = true;
  const drawImage = vi.fn();
  const closeFrame = vi.fn();
  const configure = vi.fn();
  const closeDecoder = vi.fn();
  let decodeFrame: (width: number, height: number) => void;
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({
    drawImage,
  } as unknown as CanvasRenderingContext2D);
  vi.stubGlobal("EncodedVideoChunk", class {});
  vi.stubGlobal(
    "VideoDecoder",
    class {
      configure = configure;
      close = closeDecoder;
      decodeQueueSize = 0;
      constructor(init: VideoDecoderInit) {
        decodeFrame = (displayWidth, displayHeight) =>
          init.output({
            displayWidth,
            displayHeight,
            close: closeFrame,
          } as unknown as VideoFrame);
      }
      decode() {
        decodeFrame(1100, 1600);
      }
    },
  );
  const packet = new Uint8Array([
    0, 0, 0, 1, 0x67, 0x64, 0, 0x28, 0, 0, 0, 1, 0x65, 1,
  ]).buffer;
  let received = false;
  let rejectRead: (error: Error) => void = () => {};
  calls.mockImplementation(async (command) => {
    if (command === "status") return structuredClone(status);
    if (command === "frame") {
      if (received)
        return new Promise((_, reject) => {
          rejectRead = reject;
        });
      received = true;
      return packet;
    }
  });
  await render();
  expect(calls).toHaveBeenCalledWith("frame", { stream: 11 });
  expect(configure).toHaveBeenCalledWith({
    codec: "avc1.640028",
    optimizeForLatency: true,
  });
  expect(drawImage).toHaveBeenCalledOnce();
  expect(stage().querySelector("canvas")?.hidden).toBe(true);
  expect(closeFrame).toHaveBeenCalledOnce();
  expect(calls).toHaveBeenCalledWith("request", {
    request: {
      type: "picture",
      inner: false,
      stream: 11,
      width: 1100,
      height: 1600,
    },
  });
  expect(button("Attach UxPlay")).toBeUndefined();
  status.attached = true;
  status.display = { width: 1100, height: 1600, key: "phone", revision: 12 };
  status.receiverPin = null;
  status.available = [true, true, true, true, true];
  await tick();
  press("a", "KeyA");
  expect(calls).not.toHaveBeenCalledWith("request", {
    request: expect.objectContaining({ type: "input" }),
  });
  act(() => button("Set up control").click());
  expect(document.querySelector("dialog[open]")?.textContent).toContain(
    "AssistiveTouch",
  );
  expect(document.querySelector("select")).toBeNull();
  act(() => button("Allow & remember").click());
  const initial = {
    mode: "precise",
    orientation: "portrait",
    ratio: "full",
  } as const;
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "enable", ticket: status.ticket, settings: initial },
  });
  status.activeSettings = initial;
  status.token = 9;
  await tick();
  expect(button("Allow & remember")).toBeUndefined();
  expect(document.activeElement).toBe(stage());
  const live = stage().querySelector("canvas");
  expect(live?.hidden).toBe(false);
  stage().getBoundingClientRect = () => new DOMRect(0, 58, 580, 600);
  stage().parentElement!.getBoundingClientRect = () =>
    new DOMRect(0, 0, 580, 796);
  decodeFrame!(1080, 760);
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: {
      type: "picture",
      stream: 11,
      inner: true,
      width: 1080,
      height: 760,
    },
  });
  status.layoutPending = true;
  status.ticket = 13;
  status.display = { width: 1080, height: 760, key: "phone", revision: 13 };
  status.activeSettings = {
    orientation: "topRight",
    ratio: "full",
    mode: "touch",
  };
  status.savedSettings = status.activeSettings;
  calls.mockClear();
  await tick();
  expect(stage().querySelector("canvas")).toBe(live);
  expect(stage().querySelector("output")).toBeNull();
  expect(document.body.textContent).toContain("Input paused");
  expect(calls).toHaveBeenCalledWith("request", {
    request: {
      type: "layout",
      revision: 13,
      area: { x: 0, y: 87, width: 870, height: 900 },
      viewport: { x: 0, y: 0, width: 870, height: 1194 },
    },
  });
  press("a", "KeyA");
  expect(calls).not.toHaveBeenCalledWith("request", {
    request: expect.objectContaining({ type: "input" }),
  });
  stage().getBoundingClientRect = () => new DOMRect(0, 58, 500, 500);
  stage().parentElement!.getBoundingClientRect = () =>
    new DOMRect(0, 0, 500, 696);
  await tick();
  expect(calls).toHaveBeenCalledWith("request", {
    request: {
      type: "layout",
      revision: 13,
      area: { x: 0, y: 87, width: 750, height: 750 },
      viewport: { x: 0, y: 0, width: 750, height: 1044 },
    },
  });
  status.layoutPending = false;
  await tick();
  expect(document.body.textContent).toContain("Input active");
  expect(stage().querySelector("canvas")).toBe(live);
  expect(closeDecoder).not.toHaveBeenCalled();
  expect(button("Allow & remember")).toBeUndefined();
  expect(calls).not.toHaveBeenCalledWith("request", {
    request: expect.objectContaining({ type: "enable" }),
  });
  press("r", "KeyR", true);
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "reverse", ticket: 13 },
  });
  press("a", "KeyA");
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: expect.objectContaining({ type: "input", token: 9, revision: 13 }),
  });
  status.sentMode = "touch";
  await tick();
  expect(document.body.textContent).toContain("Touch sequence sent");
  press("Escape", "Escape");
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "disable" },
  });
  decodeFrame!(1100, 1600);
  status.token = null;
  status.activeSettings = null;
  status.ticket = 14;
  status.display = { width: 1100, height: 1600, key: "phone", revision: 14 };
  status.savedSettings = {
    orientation: "portrait",
    ratio: "full",
    mode: "touch",
  };
  await tick();
  expect(button("Allow & remember")).toBeUndefined();
  expect(button("Enable input").disabled).toBe(false);
  clickLabel("Control settings");
  expect(
    document.querySelector<HTMLSelectElement>('[aria-label="Orientation"]')
      ?.value,
  ).toBe("portrait");
  expect(calls).not.toHaveBeenCalledWith("request", {
    request: expect.objectContaining({ type: "enable" }),
  });
  clickLabel("Close settings");
  button("Disconnect").click();
  expect(closeDecoder).toHaveBeenCalledOnce();
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "stopReceiver" },
  });
  await act(async () => rejectRead(new Error("stopped")));
  expect(document.body.textContent).not.toContain("interrupted");
});

it("stops a bundled session if video decoding is unavailable", async () => {
  status.bundled = true;
  status.receiverPin = "1234";
  status.stream = 1;
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
  await render();
  expect(calls).toHaveBeenCalledWith("request", {
    request: { type: "stopReceiver" },
  });
  expect(document.body.textContent).toContain("WebView2");
  press("Escape", "Escape");
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "disable" },
  });
});

it("coalesces resize events and measures the final bounds without restarting input", async () => {
  status.bundled = true;
  status.attached = true;
  status.bluetooth = true;
  status.available = [true, true, true, true, false];
  await render();
  calls.mockClear();
  const el = stage();
  for (const width of [650, 625, 501]) {
    el.getBoundingClientRect = () => new DOMRect(0, 58, width, 600);
    el.parentElement!.getBoundingClientRect = () =>
      new DOMRect(0, 0, width, 796);
    window.dispatchEvent(new Event("resize"));
  }
  await act(async () => {
    await vi.advanceTimersByTimeAsync(80);
  });
  expect(calls.mock.calls).toEqual([
    [
      "request",
      {
        request: {
          type: "layout",
          area: { x: 0, y: 87, width: 752, height: 900 },
          viewport: { x: 0, y: 0, width: 752, height: 1194 },
        },
      },
    ],
  ]);
  expect(button("Pair iPhone")).toBeDefined();
  expect(document.querySelector('[aria-checked="true"]')).toBeNull();
  expect(button("Allow & remember").disabled).toBe(true);
});

it("requires the absolute mouse and aims in screen coordinates on a wide display", async () => {
  status.bundled = status.bluetooth = status.attached = true;
  status.display = { key: "phone", width: 1080, height: 760, revision: 8 };
  status.available = [true, true, true, true, false];
  await render();
  clickLabel("Control settings");
  const mode = document.querySelector<HTMLSelectElement>(
    '[aria-label="Input mode"]',
  )!;
  expect(mode.value).toBe("precise");
  expect(button("Allow & remember").disabled).toBe(true);
  expect(document.body.textContent).toContain("Re-pair Bluetooth");
  status.available = [false, false, false, false, true];
  await tick();
  const settings = {
    mode: "precise",
    orientation: "portrait",
    ratio: "full",
  } as const;
  act(() => button("Allow & remember").click());
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "enable", ticket: 1, settings },
  });
  status.activeSettings = settings;
  status.token = 4;
  await tick();
  expect(document.querySelector(".keys")?.textContent).toBe("Precise");
  press("r", "KeyR", true);
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "reverse", ticket: 1 },
  });

  calls.mockClear();
  function hover(x: number) {
    stage().dispatchEvent(
      new PointerEvent("pointermove", {
        clientX: x,
        clientY: 10,
        isPrimary: true,
        bubbles: true,
      }),
    );
  }
  hover(20);
  hover(22);
  await act(async () => {
    await vi.advanceTimersByTimeAsync(35);
  });
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: {
      type: "input",
      token: 4,
      revision: 8,
      input: { type: "move", point: { x: 33, y: 15 } },
    },
  });
  hover(23);
  act(() => {
    window.dispatchEvent(new Event("blur"));
  });
  await act(async () => {
    await vi.advanceTimersByTimeAsync(35);
  });
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "pause" },
  });
});

it.each(["precise", "pointer"] as const)(
  "shows a sent release only for the active %s mode",
  async (mode) => {
    status.bundled = status.bluetooth = status.attached = true;
    status.available = [true, true, true, true, true];
    status.token = 4;
    status.activeSettings = { mode, orientation: "portrait", ratio: "full" };
    status.sentMode = "touch";
    await render();
    expect(document.body.textContent).not.toContain("Touch sequence sent");
    expect(document.body.textContent).not.toContain("Pointer release sent");
    status.sentMode = mode;
    await tick();
    expect(document.body.textContent).toContain("Pointer release sent");
    act(() => {
      window.dispatchEvent(new Event("blur"));
    });
    expect(document.body.textContent).not.toContain("Pointer release sent");
  },
);

it("sends a precise wheel turn at the scaled cursor position only while active", async () => {
  status.bundled = status.bluetooth = status.attached = true;
  status.display = { key: "phone", width: 1080, height: 760, revision: 8 };
  status.available = [false, false, false, false, true];
  status.activeSettings = {
    mode: "precise",
    orientation: "portrait",
    ratio: "full",
  };
  status.token = 4;
  await render();
  calls.mockClear();
  const wheel = (options: WheelEventInit = {}) =>
    stage().dispatchEvent(
      new WheelEvent("wheel", {
        bubbles: true,
        clientX: 20,
        clientY: 40,
        deltaY: 100,
        ...options,
      }),
    );
  wheel({ ctrlKey: true });
  wheel({ buttons: 1 });
  wheel({ deltaX: 90, deltaY: 0 });
  expect(calls).not.toHaveBeenCalled();
  wheel();
  expect(calls).toHaveBeenCalledExactlyOnceWith("request", {
    request: {
      type: "input",
      revision: 8,
      token: 4,
      input: { type: "wheel", point: { x: 30, y: 60 }, down: true },
    },
  });
  act(() => {
    window.dispatchEvent(new Event("blur"));
  });
  await tick();
  calls.mockClear();
  wheel({ deltaY: -100 });
  expect(calls).not.toHaveBeenCalled();
});

it.each(["blur", "Escape", "leave", "resize", "click"])(
  "cancels a queued Precise scroll on %s",
  async (action) => {
    status.bundled = status.bluetooth = status.attached = true;
    status.display = { key: "phone", width: 1080, height: 760, revision: 8 };
    status.available = [false, false, false, false, true];
    status.activeSettings = {
      mode: "precise",
      orientation: "portrait",
      ratio: "full",
    };
    status.token = 4;
    await render();
    calls.mockClear();
    stage().dispatchEvent(
      new WheelEvent("wheel", { bubbles: true, deltaY: 400 }),
    );
    expect(calls).toHaveBeenCalledTimes(1);
    act(() => {
      if (action === "Escape") press("Escape", "Escape");
      else if (action === "leave")
        stage().dispatchEvent(
          new PointerEvent("pointerout", { bubbles: true }),
        );
      else if (action === "click") {
        stage().setPointerCapture = vi.fn();
        stage().dispatchEvent(
          new PointerEvent("pointerdown", {
            button: 0,
            isPrimary: true,
            bubbles: true,
          }),
        );
      } else window.dispatchEvent(new Event(action));
    });
    calls.mockClear();
    await tick();
    expect(calls).not.toHaveBeenCalledWith("request", {
      request: expect.objectContaining({
        input: expect.objectContaining({ type: "wheel" }),
      }),
    });
  },
);

it("pauses gestures while editing and applies settings to the active session only", async () => {
  status.bundled = status.bluetooth = status.attached = true;
  status.available = [true, true, true, true, true];
  status.token = 9;
  status.activeSettings = {
    mode: "precise",
    orientation: "portrait",
    ratio: "full",
  };
  await render();
  calls.mockClear();
  clickLabel("Control settings");
  press("a", "KeyA");
  press("r", "KeyR", true);
  expect(calls.mock.calls).toEqual([
    ["request", { request: { type: "pause" } }],
  ]);
  const mode = document.querySelector<HTMLSelectElement>(
    '[aria-label="Input mode"]',
  )!;
  act(() => {
    mode.value = "pointer";
    mode.dispatchEvent(new Event("change", { bubbles: true }));
  });
  act(() => button("Apply changes").click());
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: {
      type: "configure",
      ticket: 1,
      token: 9,
      settings: { mode: "pointer", orientation: "portrait", ratio: "full" },
    },
  });
  expect(document.activeElement).toBe(stage());
  clickLabel("Control settings");
  press("Escape", "Escape");
  expect(document.querySelector("dialog[open]")).toBeNull();
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "disable" },
  });
  clickLabel("Control settings");
  status.token = null;
  status.activeSettings = null;
  status.ticket++;
  await tick();
  expect(document.querySelector("dialog[open]")).toBeNull();
  expect(calls).not.toHaveBeenCalledWith("request", {
    request: expect.objectContaining({ type: "enable" }),
  });
});

const clipInfo = {
  addresses: ["192.168.10.2"],
  host: "SHA256:pc",
  paired: null,
  candidate: null,
  trigger: null,
};

async function activeMirror() {
  status.bundled = status.attached = status.bluetooth = true;
  status.token = 8;
  status.available = [true, true, true, true, true];
  await render();
  calls.mockClear();
}

function chord(code: string, repeat = false) {
  stage().dispatchEvent(
    new KeyboardEvent("keydown", {
      code,
      ctrlKey: true,
      shiftKey: true,
      repeat,
      bubbles: true,
    }),
  );
}

it("pairs clipboard separately and requires an explicit key match", async () => {
  await activeMirror();
  expect(calls).not.toHaveBeenCalledWith("clipboard", expect.anything());
  calls.mockImplementation(async (command, args) => {
    if (command === "status") return structuredClone(status);
    if (command !== "clipboard") return;
    const { action } = args as { action: { type: string } };
    return {
      ...clipInfo,
      candidate: action.type === "pair" ? "SHA256:phone" : null,
      paired: ["confirm", "assign"].includes(action.type)
        ? clipInfo.addresses[0]
        : null,
    };
  });
  await act(async () => clickLabel("Universal Clipboard"));
  expect(calls).toHaveBeenLastCalledWith("clipboard", {
    token: 8,
    action: { type: "inspect" },
  });
  expect(document.querySelector("dialog[open]")?.textContent).toContain(
    clipInfo.host,
  );
  expect(button("Send to iPhone")).toBeUndefined();
  await act(async () => button("Start pairing").click());
  expect(calls).toHaveBeenLastCalledWith("clipboard", {
    token: 8,
    action: { type: "pair", address: "192.168.10.2" },
  });
  expect(document.querySelector("dialog[open]")?.textContent).toContain(
    "SHA256:phone",
  );
  chord("KeyV");
  expect(button("Send to iPhone")).toBeUndefined();
  await act(async () => button("Hashes match").click());
  expect(calls).toHaveBeenLastCalledWith("clipboard", {
    token: 8,
    action: { type: "confirm", phone: "SHA256:phone" },
  });
  expect(button("Send to iPhone")).toBeDefined();
  expect(
    document.querySelector<HTMLInputElement>(".clip-check input")?.checked,
  ).toBe(false);
  await act(async () => button("From PC · Ctrl+Shift+8").click());
  expect(calls).toHaveBeenLastCalledWith("clipboard", {
    token: 8,
    action: { type: "assign", trigger: "keyboard", receive: false },
  });
  expect(calls).not.toHaveBeenCalledWith("clipboard", {
    token: 8,
    action: { type: "send" },
  });
  await act(async () => button("Forget clipboard pairing").click());
  expect(calls).toHaveBeenLastCalledWith("clipboard", {
    token: 8,
    action: { type: "forget" },
  });
});

it("assigns spare buttons without transferring and keeps triggers opt-in and exclusive", async () => {
  await activeMirror();
  calls.mockImplementation(async (command, args) => {
    if (command === "status") return structuredClone(status);
    if (command !== "clipboard") return;
    const { action } = args as {
      action: { type: string; trigger: string | null };
    };
    return {
      ...clipInfo,
      paired: clipInfo.addresses[0],
      trigger: action.type === "automate" ? action.trigger : "keyboard",
    };
  });
  await act(async () => clickLabel("Universal Clipboard"));
  const [buttons, keys] =
    document.querySelectorAll<HTMLInputElement>(".clip-check input");
  expect(keys.checked).toBe(true);
  expect(buttons.checked).toBe(false);
  calls.mockClear();
  await act(async () => button("From PC · Button 2").click());
  await act(async () => button("To PC · Button 3").click());
  expect(calls.mock.calls).toEqual(
    [false, true].map((receive) => [
      "clipboard",
      { token: 8, action: { type: "assign", trigger: "buttons", receive } },
    ]),
  );
  expect(buttons.checked).toBe(false);
  await act(async () => buttons.click());
  expect(calls).toHaveBeenLastCalledWith("clipboard", {
    token: 8,
    action: { type: "automate", trigger: "buttons" },
  });
  expect(keys.checked).toBe(false);
  expect(buttons.checked).toBe(true);
  status.available[0] = false;
  await tick();
  expect(button("From PC · Button 2").disabled).toBe(false);
  status.available[4] = false;
  await tick();
  expect(button("From PC · Button 2").disabled).toBe(true);
  await act(async () => buttons.click());
  expect(calls).toHaveBeenLastCalledWith("clipboard", {
    token: 8,
    action: { type: "automate", trigger: null },
  });
  expect(buttons.disabled).toBe(true);
  expect(keys.checked).toBe(false);
});

it("reports Bluetooth confirmation only after assignment completes and shows failures inline", async () => {
  await activeMirror();
  const paired = { ...clipInfo, paired: clipInfo.addresses[0] };
  calls.mockImplementation(async (command) => {
    if (command === "status") return structuredClone(status);
    if (command === "clipboard") return paired;
  });
  await act(async () => clickLabel("Universal Clipboard"));
  const assign = button("From PC · Button 2");
  const section = assign.closest("details")!;
  act(() => {
    window.dispatchEvent(new Event("blur"));
  });
  expect(assign.disabled).toBe(true);
  expect(section.textContent).toContain("Input paused");
  act(() => {
    window.dispatchEvent(new Event("focus"));
  });
  let confirm!: (value: typeof paired) => void;
  calls.mockReturnValueOnce(
    new Promise<typeof paired>((resolve) => {
      confirm = resolve;
    }),
  );
  act(() => assign.click());
  expect(section.textContent).toContain("Sending over Bluetooth");
  expect(section.textContent).not.toContain("sent over Bluetooth");
  await act(async () => confirm(paired));
  expect(section.textContent).toContain("Button 2 sent over Bluetooth");
  calls.mockRejectedValueOnce("Trigger interrupted");
  await act(async () => assign.click());
  expect(section.textContent).not.toContain("sent over Bluetooth");
  expect(section.querySelector('[role="alert"]')?.textContent).toBe(
    "Trigger interrupted",
  );
});

it("sends a single selected Paste key only for Ctrl+V in the focused mirror", async () => {
  await activeMirror();
  calls.mockImplementation(async (cmd) =>
    cmd === "status"
      ? structuredClone(status)
      : { ...clipInfo, paired: clipInfo.addresses[0] },
  );
  for (const key of ["keyboard", "consumer"] as const) {
    await act(async () => clickLabel("Universal Clipboard"));
    const select = document.querySelector<HTMLSelectElement>(
      "dialog.clipboard select",
    )!;
    expect(select.value).toBe(key === "keyboard" ? "command" : "keyboard");
    calls.mockClear();
    act(() => {
      select.value = key;
      select.dispatchEvent(new Event("change", { bubbles: true }));
    });
    press("v", "KeyV", true);
    expect(calls).not.toHaveBeenCalled();
    clickLabel("Close clipboard");
    press("v", "KeyV", true);
    expect(calls.mock.calls).toEqual([
      [
        "request",
        {
          request: {
            type: "input",
            token: 8,
            input: { type: "pasteKey", key },
          },
        },
      ],
    ]);
    press("c", "KeyC", true);
    expect(calls).toHaveBeenLastCalledWith("request", {
      request: {
        type: "input",
        token: 8,
        input: { type: "edit", paste: false },
      },
    });
    await act(async () => chord("KeyV"));
    expect(calls).toHaveBeenLastCalledWith("clipboard", {
      token: 8,
      action: { type: "send" },
    });
  }
  status.available[2] = false;
  await tick();
  calls.mockClear();
  act(() => press("v", "KeyV", true));
  expect(calls).not.toHaveBeenCalled();
  expect(document.body.textContent).toContain("Selected Paste key unavailable");
});

it("uses separate transfer hotkeys only on the active mirror and never auto-pastes", async () => {
  await activeMirror();
  calls.mockImplementation(async (cmd) =>
    cmd === "status"
      ? structuredClone(status)
      : { ...clipInfo, paired: clipInfo.addresses[0] },
  );
  await act(async () => {
    chord("KeyV");
    chord("KeyV", true);
  });
  expect(calls.mock.calls).toEqual([
    ["clipboard", { token: 8, action: { type: "send" } }],
  ]);
  await act(async () => chord("KeyC"));
  expect(calls).toHaveBeenLastCalledWith("clipboard", {
    token: 8,
    action: { type: "receive" },
  });
  expect(document.body.textContent).toContain("Copied to Windows");
  press("v", "KeyV", true);
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "input", token: 8, input: { type: "edit", paste: true } },
  });
  press("c", "KeyC", true);
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "input", token: 8, input: { type: "edit", paste: false } },
  });
  calls.mockClear();
  act(() => {
    window.dispatchEvent(new Event("blur"));
  });
  chord("KeyV");
  status.token = null;
  await tick();
  chord("KeyC");
  expect(calls).not.toHaveBeenCalledWith("clipboard", expect.anything());
  expect(
    document.querySelector('button[aria-label="Universal Clipboard"]'),
  ).toBeNull();
});
