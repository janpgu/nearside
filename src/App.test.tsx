// @vitest-environment jsdom
import { act, Profiler } from "react";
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
  expect(document.querySelector('[aria-label="iPhone input"]')).toBeNull();
  status.attached = status.bluetooth = true;
  status.savedSettings = {
    ratio: "full",
    orientation: "portrait",
    mode: "touch",
  };
  status.available[3] = true;
  await tick();
  expect(button("Pair iPhone")).toBeTruthy();
  expect(document.querySelector('[aria-label="iPhone input"]')).toBeNull();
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
  status.savedSettings = {
    mode: "touch",
    ratio: "full",
    orientation: "portrait",
  };
  await render();
  press("a", "KeyA");
  expect(calls).not.toHaveBeenCalledWith("request", expect.anything());
  status.token = 3;
  await tick();
  expect(document.activeElement).toBe(stage());
  press("s", "KeyS", true);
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

it("keeps approved settings through Esc and resets them for an unknown phone", async () => {
  status.attached = status.bluetooth = true;
  status.available = [true, true, true, true, false];
  status.activeSettings = {
    mode: "pointer",
    ratio: "full",
    orientation: "portrait",
  };
  status.savedSettings = status.activeSettings;
  status.token = 4;
  await render();
  act(() => press("Escape", "Escape"));
  status.token = status.activeSettings = null;
  await tick();
  clickLabel("Control settings");
  const mode = () =>
    document.querySelector<HTMLSelectElement>('[aria-label="Input mode"]')!
      .value;
  expect(mode()).toBe("pointer");
  status.ticket++;
  status.savedSettings = null;
  await tick();
  expect(mode()).toBe("precise");
});

it("uses the current phone settings even if the attachment ticket hasn't changed", async () => {
  status.attached = true;
  await render();
  clickLabel("Control settings");
  const mode = () =>
    document.querySelector<HTMLSelectElement>('[aria-label="Input mode"]')!
      .value;
  expect(mode()).toBe("precise");
  status.savedSettings = {
    mode: "touch",
    ratio: "full",
    orientation: "portrait",
  };
  await tick();
  expect(mode()).toBe("touch");
  status.savedSettings = null;
  await tick();
  expect(mode()).toBe("precise");
});

it("keeps copy and paste on the focused phone and ignores transfer chords", async () => {
  status.attached = status.bluetooth = true;
  status.available[3] = true;
  status.token = 8;
  await render();
  calls.mockClear();
  for (const code of ["KeyC", "KeyV"]) {
    stage().dispatchEvent(
      new KeyboardEvent("keydown", {
        code,
        ctrlKey: true,
        shiftKey: true,
        bubbles: true,
      }),
    );
    press(code.slice(-1).toLowerCase(), code, true);
  }
  expect(calls.mock.calls).toEqual(
    [false, true].map((paste) => [
      "request",
      { request: { type: "input", token: 8, input: { type: "edit", paste } } },
    ]),
  );
  act(() => {
    window.dispatchEvent(new Event("blur"));
  });
  calls.mockClear();
  press("v", "KeyV", true);
  expect(calls).not.toHaveBeenCalled();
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
    request: { type: "blur" },
  });
  expect(document.body.textContent).toContain("Input paused");
  expect(button("Control").getAttribute("aria-checked")).toBe("true");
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
  expect(button("Start Bluetooth")).toBeTruthy();
  expect(document.querySelector('[aria-label="iPhone input"]')).toBeNull();
});

it("uses physical pixels for clicks on the decoded picture", async () => {
  await render();
  stage().getBoundingClientRect = () => new DOMRect(0, 58, 580, 600);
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
  await render();
  act(() => button("Connect iPhone").click());
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "startReceiver" },
  });
  expect(document.body.textContent).not.toContain("Start UxPlay…");
});

it("allows a new connection after a start and stop between polls", async () => {
  await render();
  await act(async () => button("Connect iPhone").click());
  expect(button("Connecting").disabled).toBe(true);
  status.ticket += 2;
  await tick();
  expect(button("Connect iPhone").disabled).toBe(false);
  calls.mockRejectedValueOnce(new Error("Start failed"));
  await act(async () => button("Connect iPhone").click());
  expect(button("Connect iPhone").disabled).toBe(false);
  expect(stage().textContent).toContain("Start failed");
});

it("keeps the receiver code across retries, hides it on attach and clears it on exit", async () => {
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
  expect(document.querySelector("dialog[open] select")).toBeNull();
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
  calls.mockRejectedValueOnce(new Error("Disconnect unavailable"));
  await act(async () => button("Disconnect").click());
  expect(closeDecoder).not.toHaveBeenCalled();
  expect(document.body.textContent).toContain("Disconnect unavailable");
  await act(async () => button("Disconnect").click());
  expect(closeDecoder).toHaveBeenCalledOnce();
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "stopReceiver" },
  });
  await act(async () => rejectRead(new Error("stopped")));
  expect(document.body.textContent).not.toContain("interrupted");
});

it("stops a bundled session if video decoding is unavailable", async () => {
  status.receiverPin = "1234";
  status.stream = 1;
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
  await render();
  expect(calls).toHaveBeenCalledWith("request", {
    request: { type: "videoFailed", stream: 1 },
  });
  expect(document.body.textContent).toContain("WebView2");
  press("Escape", "Escape");
  expect(calls).toHaveBeenLastCalledWith("request", {
    request: { type: "disable" },
  });
});

it("clears a decoder failure after a replacement picture without restoring control", async () => {
  status.stream = 11;
  status.receiverPin = "1111";
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
  await render();
  expect(document.body.textContent).toContain("WebView2");
  status.stream = status.receiverPin = null;
  status.standby = status.recovering = true;
  await tick();
  expect(stage().textContent).toContain("Starting AirPlay");
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(
    {} as CanvasRenderingContext2D,
  );
  vi.stubGlobal(
    "VideoDecoder",
    class {
      close() {}
    },
  );
  status.stream = 12;
  status.standby = status.recovering = false;
  status.attached = true;
  await tick();
  expect(document.body.textContent).not.toContain("WebView2");
  expect(calls).not.toHaveBeenCalledWith("request", {
    request: expect.objectContaining({ type: "enable" }),
  });
});

it("coalesces resize events and measures the final bounds without restarting input", async () => {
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
  status.bluetooth = status.attached = true;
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
    request: { type: "blur" },
  });
});

it.each(["precise", "pointer"] as const)(
  "shows a sent release only for the active %s mode",
  async (mode) => {
    status.bluetooth = status.attached = true;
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
  status.bluetooth = status.attached = true;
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
    status.bluetooth = status.attached = true;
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
  status.bluetooth = status.attached = true;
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

async function liveMirror() {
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

it("enters a floating mirror and resets its mouse mode on disconnect", async () => {
  await liveMirror();
  clickLabel("Mirror tools");
  await act(async () => button("Picture in picture").click());
  expect(calls).toHaveBeenCalledWith("mirror_window", {
    compact: true,
    pinned: true,
  });
  clickLabel("Mirror tools");
  await act(async () => button("Click through").click());
  expect(calls).toHaveBeenCalledWith("click_through");
  status.stream = status.token = null;
  status.attached = false;
  await tick();
  expect(calls).toHaveBeenCalledWith("mirror_window", {
    compact: false,
    pinned: false,
  });
});

it("forgets only the current pairing from control settings", async () => {
  status.savedSettings = {
    mode: "precise",
    ratio: "full",
    orientation: "portrait",
  };
  status.profileCount = 2;
  await liveMirror();
  clickLabel("Control settings");
  act(() => button("Forget this device").click());
  expect(calls).toHaveBeenCalledWith("request", {
    request: { type: "forgetDevice", ticket: status.ticket },
  });
});
it("keeps saved shortcuts and frees keys from removed actions", async () => {
  const storage = "nearside.shortcuts";
  localStorage.setItem(
    storage,
    JSON.stringify({
      home: "F2",
      switcher: "",
      screenshot: "F8",
      record: "F9",
      floating: "F10",
      borderless: "F11",
      extract: "F4",
    }),
  );
  try {
    await liveMirror();
    const event = new KeyboardEvent("keydown", {
      key: "F4",
      code: "F4",
      bubbles: true,
      cancelable: true,
    });
    act(() => {
      stage().dispatchEvent(event);
    });
    expect(event.defaultPrevented).toBe(false);
    expect(document.querySelector("dialog[open]")).toBeNull();
    clickLabel("Mirror tools");
    act(() => button("Preferences").click());
    const home = document.querySelector<HTMLSelectElement>(
      '[aria-label="Home shortcut"]',
    )!;
    expect(home.value).toBe("F2");
    expect(
      Array.from(home.options).find((option) => option.value === "F4")
        ?.disabled,
    ).toBe(false);
    act(() => {
      home.value = "F4";
      home.dispatchEvent(new Event("change", { bubbles: true }));
    });
    expect(JSON.parse(localStorage.getItem(storage)!)).toEqual({
      home: "F4",
      switcher: "",
      screenshot: "F8",
      record: "F9",
      floating: "F10",
      borderless: "F11",
    });
  } finally {
    localStorage.removeItem(storage);
  }
});

it("remaps mirror shortcuts, reserves assigned keys and resets defaults", async () => {
  await liveMirror();
  clickLabel("Mirror tools");
  act(() => button("Preferences").click());
  const home = document.querySelector<HTMLSelectElement>(
    '[aria-label="Home shortcut"]',
  )!;
  expect(home.value).toBe("F6");
  expect(home.querySelectorAll("option:disabled")).toHaveLength(5);
  act(() => {
    home.value = "F2";
    home.dispatchEvent(new Event("change", { bubbles: true }));
  });
  expect(JSON.parse(localStorage.getItem("nearside.shortcuts")!).home).toBe(
    "F2",
  );
  press("F2", "F2");
  clickLabel("Close preferences");
  calls.mockClear();
  act(() => {
    press("F6", "F6");
    press("F2", "F2", true);
    stage().dispatchEvent(
      new KeyboardEvent("keydown", { key: "F2", repeat: true, bubbles: true }),
    );
    press("F2", "F2");
    press("F7", "F7");
  });
  const commands = calls.mock.calls.filter(
    ([cmd, args]) =>
      cmd === "request" &&
      (args as { request: { type: string } }).request.type === "input",
  );
  expect(commands.map(([, args]) => args)).toEqual(
    [false, true].map((twice) => ({
      request: expect.objectContaining({
        token: 8,
        input: { type: "home", twice },
      }),
    })),
  );
  clickLabel("Mirror tools");
  act(() => button("Preferences").click());
  act(() => button("Reset shortcuts").click());
  expect(home.value).toBe("F6");
  localStorage.removeItem("nearside.shortcuts");
});

it("blocks phone shortcuts on blur, in dialogs and with control disabled", async () => {
  await liveMirror();
  clickLabel("Mirror tools");
  press("F6", "F6");
  clickLabel("Close mirror tools");
  act(() => {
    window.dispatchEvent(new Event("blur"));
  });
  press("F7", "F7");
  status.token = null;
  await tick();
  act(() => {
    window.dispatchEvent(new Event("focus"));
  });
  press("F6", "F6");
  expect(calls).not.toHaveBeenCalledWith("request", {
    request: expect.objectContaining({ type: "input" }),
  });
  await act(async () => press("F10", "F10"));
  expect(calls).toHaveBeenCalledWith("mirror_window", {
    compact: true,
    pinned: true,
  });
});

it("enters full screen without a grip and returns to a normal window on F11 or disconnect", async () => {
  await liveMirror();
  for (const disconnect of [false, true]) {
    clickLabel("Mirror tools");
    await act(async () => button("Full screen").click());
    expect(calls).toHaveBeenCalledWith("mirror_window", {
      compact: true,
      pinned: false,
      fullscreen: true,
    });
    expect(document.querySelector('[aria-label="Drag mirror"]')).toBeNull();
    if (disconnect) {
      status.stream = status.token = null;
      status.attached = false;
      await tick();
    } else await act(async () => press("F11", "F11"));
    expect(document.querySelector("main.compact")).toBeNull();
    expect(calls).toHaveBeenCalledWith("mirror_window", {
      compact: false,
      pinned: false,
    });
  }
});

it("toggles borderless independently of pinning and restores the normal window on disconnect", async () => {
  await liveMirror();
  clickLabel("Mirror tools");
  await act(async () => button("Always on top").click());
  expect(calls).toHaveBeenCalledWith("mirror_window", {
    compact: false,
    pinned: true,
  });
  await act(async () => button("Borderless").click());
  expect(document.querySelector("main.compact")).toBeTruthy();
  expect(calls).toHaveBeenCalledWith("mirror_window", {
    compact: true,
    pinned: true,
  });
  await act(async () => press("F11", "F11"));
  expect(document.querySelector("main.compact")).toBeNull();
  status.stream = status.token = null;
  status.attached = false;
  await tick();
  expect(calls).toHaveBeenCalledWith("mirror_window", {
    compact: false,
    pinned: false,
  });
});

it("reveals one borderless toolbar after a hover and cancels on press or blur", async () => {
  await liveMirror();
  await act(async () => press("F11", "F11"));
  const revealed = () => document.querySelector("main")!.dataset.reveal;
  const move = (clientY: number, buttons = 0) =>
    act(() => {
      stage().dispatchEvent(
        new PointerEvent("pointermove", {
          bubbles: true,
          clientY,
          buttons,
          pointerType: "mouse",
        }),
      );
    });
  move(8);
  expect(revealed()).toBeUndefined();
  move(70);
  await tick();
  expect(revealed()).toBeUndefined();
  move(8);
  await tick();
  expect(revealed()).toBe("top");
  move(32);
  expect(revealed()).toBe("top");
  move(window.innerHeight - 4);
  await tick();
  expect(revealed()).toBe("bottom");
  act(() => {
    window.dispatchEvent(new Event("blur"));
  });
  expect(revealed()).toBeUndefined();
  move(5);
  act(() => {
    stage().dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
  });
  move(5, 1);
  await tick();
  expect(revealed()).toBeUndefined();
});

it("keeps Stop MCP and the drag grip available in borderless mode", async () => {
  await liveMirror();
  status.agent = { id: 9, code: null, access: "control", frame: null };
  await tick();
  await act(async () => press("F11", "F11"));
  const grip = document.querySelector('[aria-label="Drag mirror"]')!;
  act(() => {
    grip.dispatchEvent(
      new MouseEvent("mousedown", { bubbles: true, button: 0 }),
    );
  });
  expect(calls).toHaveBeenCalledWith("drag_mirror");
  await act(async () => button("Stop MCP · Control").click());
  expect(calls).toHaveBeenCalledWith("stop_agent");
});

function mockScreenshot() {
  const data = new ArrayBuffer(16);
  const blob = { arrayBuffer: async () => data } as Blob;
  const encode = vi
    .spyOn(HTMLCanvasElement.prototype, "toBlob")
    .mockImplementation((callback) => callback(blob));
  const write = vi.fn().mockResolvedValue(undefined);
  vi.stubGlobal("navigator", { clipboard: { write } });
  vi.stubGlobal(
    "ClipboardItem",
    class {
      constructor(readonly items: Record<string, Blob>) {}
    },
  );
  calls.mockClear();
  calls.mockResolvedValue("shot.png");
  return { data, blob, encode, write };
}

it("saves and copies the same PNG with F8 without requiring Bluetooth control", async () => {
  await liveMirror();
  status.token = null;
  await tick();
  const { data, blob, encode, write } = mockScreenshot();
  await act(async () => press("F8", "F8"));
  expect(encode).toHaveBeenCalledTimes(1);
  expect(encode).toHaveBeenCalledWith(expect.any(Function), "image/png");
  expect(calls.mock.calls).toEqual([
    ["screenshot", data, { headers: { "x-nearside-stream": "12" } }],
  ]);
  expect(write).toHaveBeenCalledExactlyOnceWith([
    { items: { "image/png": blob } },
  ]);
  expect(document.body.textContent).toContain(
    "Copied to clipboard. Saved to Pictures → Nearside → shot.png",
  );
});

it("reports the saved screenshot when clipboard access fails in Mirror tools", async () => {
  await liveMirror();
  clickLabel("Mirror tools");
  const { write } = mockScreenshot();
  write.mockRejectedValue(
    new DOMException("Clipboard busy", "NotAllowedError"),
  );
  await act(async () => button("Screenshot").click());
  expect(write).toHaveBeenCalledTimes(1);
  expect(document.body.textContent).toContain(
    "Saved to Pictures → Nearside → shot.png. Couldn’t copy to clipboard.",
  );
});

it("leaves the clipboard untouched when the mirror rejects a stale screenshot", async () => {
  await liveMirror();
  const { write } = mockScreenshot();
  calls.mockRejectedValueOnce("The mirror disconnected.");
  await act(async () => press("F8", "F8"));
  expect(write).not.toHaveBeenCalled();
  expect(document.body.textContent).toContain("The mirror disconnected.");
});

it("mutes just the current stream and restores the last slider level", async () => {
  await liveMirror();
  clickLabel("Mirror tools");
  const slider = document.querySelector<HTMLInputElement>(
    '[aria-label="Mirror volume"]',
  )!;
  act(() => {
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      "value",
    )!.set!.call(slider, "37");
    slider.dispatchEvent(new Event("input", { bubbles: true }));
  });
  calls.mockClear();
  clickLabel("Mute mirror");
  clickLabel("Unmute mirror");
  await act(async () => vi.advanceTimersByTimeAsync(80));
  expect(calls.mock.calls).toEqual(
    [0, 37].map((percent) => [
      "request",
      { request: { type: "volume", stream: 12, percent } },
    ]),
  );
});

function keyboardInputs() {
  return calls.mock.calls.map(
    ([, args]) => (args as { request: { input: unknown } }).request.input,
  );
}

function chord(key: string, code: string, modifiers: KeyboardEventInit) {
  stage().dispatchEvent(
    new KeyboardEvent("keydown", { key, code, bubbles: true, ...modifiers }),
  );
}

it("sends physical positions even after upgrading with translation enabled", async () => {
  localStorage.setItem("keyboard", "qwertz");
  try {
    await liveMirror();
    expect(button("Swiss German")).toBeUndefined();
    press("z", "KeyY");
    press("ü", "BracketLeft");
    press("Dead", "Equal");
    chord(">", "IntlBackslash", { shiftKey: true });
    press("k", "KeyK", true);
    press("ArrowUp", "ArrowUp");
    expect(keyboardInputs()).toEqual([
      { type: "key", code: "KeyY", shift: false },
      { type: "key", code: "BracketLeft", shift: false },
      { type: "key", code: "Equal", shift: false },
      { type: "key", code: "IntlBackslash", shift: true },
      { type: "key", code: "ArrowUp", shift: false },
    ]);
  } finally {
    localStorage.removeItem("keyboard");
  }
});

it("keeps Shift and the Alt side without treating AltGraph as a Ctrl shortcut", async () => {
  await liveMirror();
  chord("a", "KeyA", { altKey: true });
  chord("@", "Digit2", { modifierAltGraph: true });
  chord("€", "KeyE", { modifierAltGraph: true, altKey: true, ctrlKey: true });
  chord("Dead", "KeyV", { modifierAltGraph: true, ctrlKey: true });
  chord("|", "IntlBackslash", { modifierAltGraph: true, shiftKey: true });
  expect(keyboardInputs()).toEqual([
    { type: "key", code: "KeyA", shift: false, alt: "left" },
    { type: "key", code: "Digit2", shift: false, alt: "right" },
    { type: "key", code: "KeyE", shift: false, alt: "right" },
    { type: "key", code: "KeyV", shift: false, alt: "right" },
    { type: "key", code: "IntlBackslash", shift: true, alt: "right" },
  ]);
});

it("recognizes Ctrl+Alt as AltGr only while right Alt is held in the mirror", async () => {
  await liveMirror();
  const ctrlAlt = { ctrlKey: true, altKey: true };
  chord("r", "KeyR", ctrlAlt);
  chord("Alt", "AltRight", ctrlAlt);
  chord("@", "Digit2", ctrlAlt);
  stage().dispatchEvent(
    new KeyboardEvent("keyup", { code: "AltRight", bubbles: true }),
  );
  chord("r", "KeyR", ctrlAlt);
  chord("Alt", "AltRight", ctrlAlt);
  expect(keyboardInputs()).toEqual([
    { type: "key", code: "Digit2", shift: false, alt: "right" },
  ]);
  act(() => {
    window.dispatchEvent(new Event("blur"));
  });
  calls.mockClear();
  chord("@", "Digit2", { modifierAltGraph: true });
  act(() => {
    window.dispatchEvent(new Event("focus"));
  });
  chord("v", "KeyV", ctrlAlt);
  chord("ArrowLeft", "ArrowLeft", { altKey: true });
  chord("a", "KeyA", { metaKey: true });
  chord("a", "KeyA", { isComposing: true });
  expect(calls).not.toHaveBeenCalled();
});

it("samples the chosen edge only with focused Precise control outside dialogs", async () => {
  status.display = { key: "phone", revision: 4, width: 600, height: 900 };
  status.activeSettings = {
    mode: "precise",
    ratio: "full",
    orientation: "portrait",
  };
  await liveMirror();
  const samples = () =>
    calls.mock.calls.filter(
      ([name, args]) =>
        name === "request" &&
        (args as { request: { type: string } }).request.type === "edge",
    );
  await tick();
  expect(samples()).toHaveLength(0);
  clickLabel("Mirror tools");
  act(() =>
    document
      .querySelectorAll<HTMLButtonElement>(".edge-control button")[2]
      .click(),
  );
  await tick();
  expect(samples()).toHaveLength(0);
  clickLabel("Close mirror tools");
  await tick();
  expect(samples()[0]).toEqual([
    "request",
    { request: { type: "edge", token: 8, revision: 4, side: "right" } },
  ]);
  act(() => {
    window.dispatchEvent(new Event("blur"));
  });
  calls.mockClear();
  await tick();
  expect(samples()).toHaveLength(0);
  status.token = null;
  await tick();
  act(() => {
    window.dispatchEvent(new Event("focus"));
  });
  status.token = 10;
  await tick();
  await tick();
  expect(samples()).toHaveLength(0);
});

it("starts MCP only on request and asks before allowing control", async () => {
  await liveMirror();
  clickLabel("Mirror tools");
  await act(async () => button("Start MCP").click());
  expect(calls).toHaveBeenCalledWith("start_agent", { stream: 12 });
  status.agent = { id: 5, code: null, access: null, frame: null };
  await tick();
  expect(
    document.querySelector('dialog[aria-label="MCP access"][open]'),
  ).toBeTruthy();
  expect(button("Allow viewing only")).toBeUndefined();
  status.agent.code = "012345";
  status.token = null;
  await tick();
  expect(button("Allow viewing and control").disabled).toBe(true);
  expect(document.body.textContent).toContain("012345");
  await act(async () => button("Allow viewing only").click());
  expect(calls).toHaveBeenCalledWith("approve_agent", {
    id: 5,
    code: "012345",
    minutes: 10,
    control: false,
  });
  status.agent.access = "view";
  status.agent.code = null;
  await tick();
  await act(async () => button("Stop MCP").click());
  expect(calls).toHaveBeenCalledWith("stop_agent");
});

it("recalls a launcher's duration without granting it access", async () => {
  await liveMirror();
  localStorage.setItem(
    "nearside.mcp.launcher",
    JSON.stringify({ digest: "test", minutes: 60 }),
  );
  status.agent = {
    id: 6,
    code: "123456",
    access: null,
    frame: null,
    launcher: { name: "Test.exe", digest: "test" },
  };
  await tick();
  expect(document.body.textContent).toContain("Test.exe (remembered)");
  expect(
    document.querySelector<HTMLSelectElement>("dialog[open] select")?.value,
  ).toBe("60");
  expect(calls.mock.calls.some(([name]) => name === "approve_agent")).toBe(
    false,
  );
  status.agent.access = "control";
  status.agent.activity = "Typing";
  await tick();
  expect(button("Stop MCP").textContent).toContain("Typing");
  localStorage.removeItem("nearside.mcp.launcher");
});

it("keeps approved MCP control on blur while ignoring manual keystrokes", async () => {
  await liveMirror();
  status.agent = { id: 5, code: null, access: "control", frame: null };
  await tick();
  calls.mockClear();
  act(() => {
    window.dispatchEvent(new Event("blur"));
  });
  press("a", "KeyA");
  expect(calls.mock.calls).toEqual([
    ["request", { request: { type: "blur" } }],
  ]);
  await act(async () => button("Stop MCP · Control").click());
  expect(calls).toHaveBeenLastCalledWith("stop_agent");
});

it("returns one in-memory image per MCP request and rejects stale dimensions", async () => {
  await liveMirror();
  const data = new ArrayBuffer(16);
  const encode = vi
    .spyOn(HTMLCanvasElement.prototype, "toBlob")
    .mockImplementation((cb) =>
      cb({ arrayBuffer: async () => data, size: data.byteLength } as Blob),
    );
  const canvas = document.querySelector("canvas")!;
  status.display = {
    key: "test",
    width: canvas.width,
    height: canvas.height,
    revision: 7,
  };
  status.agent = { id: 5, code: null, access: "control", frame: null };
  await tick();
  expect(encode).not.toHaveBeenCalled();
  status.agent.frame = {
    id: 19,
    width: canvas.width,
    height: canvas.height,
    revision: 7,
  };
  await tick();
  await tick();
  expect(encode).toHaveBeenCalledExactlyOnceWith(
    expect.any(Function),
    "image/jpeg",
    0.93,
  );
  expect(calls).toHaveBeenCalledWith("agent_frame", data, {
    headers: { "x-nearside-frame": "19" },
  });
  status.agent.frame.id = 20;
  status.agent.frame.width++;
  await tick();
  expect(encode).toHaveBeenCalledTimes(1);
  expect(calls).toHaveBeenCalledWith("agent_frame", new ArrayBuffer(0), {
    headers: { "x-nearside-frame": "20" },
  });
  expect(calls.mock.calls.some(([cmd]) => cmd === "screenshot")).toBe(false);
});

it("selects an audio endpoint for the next connection without restarting", async () => {
  await liveMirror();
  clickLabel("Mirror tools");
  act(() => button("Preferences").click());
  calls.mockImplementation(async (command) =>
    command === "audio_outputs"
      ? ["", [{ name: "Desk speakers", id: "desk" }]]
      : undefined,
  );
  const details = document.querySelector<HTMLDetailsElement>(".output-picker")!;
  await act(async () => {
    details.open = true;
    details.dispatchEvent(new Event("toggle"));
  });
  const select = details.querySelector("select")!;
  expect(select.textContent).toContain("Desk speakers");
  await act(async () => {
    select.value = "desk";
    select.dispatchEvent(new Event("change", { bubbles: true }));
  });
  expect(calls).toHaveBeenLastCalledWith("choose_output", { id: "desk" });
  expect(select.value).toBe("desk");
  expect(details.textContent).toContain("next connection");
});

it("checks configured builds at launch and periodically but waits for install consent", async () => {
  status.updates = true;
  calls.mockImplementation(async (command) =>
    command === "status"
      ? structuredClone(status)
      : command === "check_update"
        ? "1.0.0"
        : undefined,
  );
  await render();
  await tick();
  expect(
    calls.mock.calls.filter(([name]) => name === "check_update"),
  ).toHaveLength(1);
  expect(calls.mock.calls.some(([name]) => name === "install_update")).toBe(
    false,
  );
  await act(async () => vi.advanceTimersByTime(6 * 60 * 60 * 1000));
  expect(
    calls.mock.calls.filter(([name]) => name === "check_update"),
  ).toHaveLength(2);
  await act(async () => button("Install 1.0.0 and restart").click());
  expect(calls).toHaveBeenCalledWith("install_update", { version: "1.0.0" });
});
it("backs off in the tray and refreshes immediately on return without doubling the poller", async () => {
  const visibility = vi
    .spyOn(document, "visibilityState", "get")
    .mockReturnValue("hidden");
  const polls = () =>
    calls.mock.calls.filter(([cmd]) => cmd === "status").length;
  await render();
  await act(async () => vi.advanceTimersByTimeAsync(9600));
  expect(polls()).toBe(10);
  visibility.mockReturnValue("visible");
  await act(async () => {
    document.dispatchEvent(new Event("visibilitychange"));
    document.dispatchEvent(new Event("visibilitychange"));
  });
  expect(polls()).toBe(11);
  await tick();
  expect(polls()).toBe(12);
});

it("skips unchanged status renders and still responds to a new connection", async () => {
  const commit = vi.fn();
  await act(async () =>
    root.render(
      <Profiler id="app" onRender={commit}>
        <App />
      </Profiler>,
    ),
  );
  commit.mockClear();
  for (let i = 0; i < 10; i++) await tick();
  expect(commit).not.toHaveBeenCalled();
  status.receiverPin = "1234";
  await tick();
  expect(commit).toHaveBeenCalled();
  expect(document.body.textContent).toContain("AirPlay code");
});

it("offers a skippable guide with replay and leaves receiver startup explicit", async () => {
  localStorage.removeItem("nearside.guide.completed");
  await render();
  expect(stage().textContent).toContain("Get connected");
  act(() => button("Next").click());
  expect(stage().textContent).toContain("Share your screen");
  act(() => button("Next").click());
  expect(stage().textContent).toContain("AssistiveTouch");
  act(() => button("Done").click());
  expect(stage().textContent).not.toContain("Get connected");
  clickLabel("Connection help");
  act(() => button("Replay setup guide").click());
  expect(document.querySelector("dialog[open]")?.textContent).toContain(
    "Get connected",
  );
  act(() => button("Skip guide").click());
  expect(calls).not.toHaveBeenCalledWith("request", {
    request: { type: "startReceiver" },
  });
  localStorage.removeItem("nearside.guide.completed");
});

it("checks local readiness while keeping the receiver and code intact", async () => {
  status.stream = 5;
  status.receiverPin = "4321";
  calls.mockImplementation(async (command) =>
    command === "status"
      ? structuredClone(status)
      : command === "check_connection"
        ? {
            network: true,
            bluetooth: "Turn on Bluetooth in Windows and retry.",
          }
        : undefined,
  );
  await render();
  act(() => button("Can’t find Nearside?").click());
  await act(async () => button("Check connection").click());
  const help = document.querySelector("dialog[open]")!;
  expect(help.textContent).toContain("Only your phone can confirm discovery");
  expect(help.textContent).toContain("Turn on Bluetooth");
  expect(help.textContent).toContain("mirror without control");
  expect(stage().querySelector("output")?.textContent).toBe("4321");
  expect(calls).not.toHaveBeenCalledWith("request", {
    request: { type: "startReceiver" },
  });
});

it("distinguishes tray standby from timed recovery and lets the user stop it", async () => {
  status.standby = status.recovering = true;
  status.receiverPin = "0421";
  await render();
  expect(stage().textContent).toContain("AirPlay ready");
  expect(button("Connect iPhone")).toBeUndefined();
  clickLabel("Preferences");
  expect(document.querySelector("dialog[open]")?.textContent).toContain(
    "Keep AirPlay ready",
  );
  clickLabel("Close preferences");
  act(() => button("Stop receiver").click());
  expect(calls).toHaveBeenCalledWith("request", {
    request: { type: "stopReceiver" },
  });
});
it("offers an explicit stop throughout recovery without issuing a new connect", async () => {
  status.recovering = true;
  await render();
  expect(stage().textContent).toContain("Reconnecting");
  expect(button("Connect iPhone")).toBeUndefined();
  status.receiverPin = "0012";
  await tick();
  expect(stage().textContent).toContain("Reconnect your iPhone");
  await act(async () => button("Stop receiver").click());
  expect(calls).toHaveBeenCalledWith("request", {
    request: { type: "stopReceiver" },
  });
  expect(calls).not.toHaveBeenCalledWith("request", {
    request: { type: "startReceiver" },
  });
});

it("keeps gesture preferences across launches and saves connection settings separately", async () => {
  calls.mockImplementation(async (command) =>
    command === "status"
      ? structuredClone(status)
      : command === "notifications_enabled"
        ? false
        : true,
  );
  await render();
  clickLabel("Preferences");
  const check = (name: string) =>
    Array.from(document.querySelectorAll(".preferences label"))
      .find((l) => l.textContent?.includes(name))!
      .querySelector("input")!;
  expect(check("Try to reconnect").checked).toBe(true);
  await act(async () => check("Keep AirPlay").click());
  expect(calls).toHaveBeenCalledWith("set_standby", { enabled: false });
  await act(async () => check("Notify me").click());
  expect(calls).toHaveBeenCalledWith("set_notifications", { enabled: true });
  act(() => check("Reverse").click());
  await act(async () => root.render(null));
  await render();
  clickLabel("Preferences");
  expect(check("Reverse").checked).toBe(true);
  localStorage.removeItem("nearside.gestures");
});

it("sends one assigned side action per mouse press only in a focused live mirror", async () => {
  localStorage.setItem(
    "nearside.gestures",
    JSON.stringify({
      speed: 1,
      reverse: false,
      swipe: true,
      back: "back",
      forward: "home",
    }),
  );
  await liveMirror();
  localStorage.removeItem("nearside.gestures");
  function side(button: number, pointerType = "mouse") {
    for (const type of ["pointerdown", "pointerup", "mouseup", "auxclick"]) {
      const event = new PointerEvent(type, {
        cancelable: true,
        bubbles: true,
        isPrimary: true,
        pointerType,
        button,
        clientX: 60,
        clientY: 100,
      });
      stage().dispatchEvent(event);
      if (pointerType === "mouse") expect(event.defaultPrevented).toBe(true);
    }
  }
  side(3);
  side(4);
  side(3, "pen");
  expect(calls.mock.calls).toEqual(
    ["back", "home"].map((action) => [
      "request",
      {
        request: expect.objectContaining({
          type: "input",
          token: 8,
          input: expect.objectContaining({ type: "side", action }),
        }),
      },
    ]),
  );
  clickLabel("Mirror tools");
  calls.mockClear();
  side(3);
  expect(calls).not.toHaveBeenCalled();
  clickLabel("Close mirror tools");
  act(() => {
    window.dispatchEvent(new Event("blur"));
  });
  calls.mockClear();
  side(4);
  expect(calls).not.toHaveBeenCalled();
});

it("applies scroll preferences and suppresses gestures over preferences", async () => {
  localStorage.setItem(
    "nearside.gestures",
    JSON.stringify({ speed: 1.5, reverse: true, swipe: false }),
  );
  await liveMirror();
  localStorage.removeItem("nearside.gestures");
  calls.mockClear();
  const wheel = (deltaX: number, deltaY: number) =>
    stage().dispatchEvent(
      new WheelEvent("wheel", { bubbles: true, deltaX, deltaY }),
    );
  wheel(190, 0);
  expect(calls).not.toHaveBeenCalled();
  await act(async () => vi.advanceTimersByTimeAsync(220));
  wheel(0, 40);
  expect(calls).toHaveBeenCalledWith("request", {
    request: expect.objectContaining({
      input: expect.objectContaining({ type: "wheel", down: false }),
    }),
  });
  clickLabel("Mirror tools");
  act(() => button("Preferences").click());
  calls.mockClear();
  wheel(0, 100);
  expect(calls).not.toHaveBeenCalled();
});

function mockTransfers(addresses = ["192.168.1.25"], paired = false) {
  let snapshot: unknown = null;
  const actions: unknown[] = [];
  calls.mockImplementation(async (command, args) => {
    switch (command) {
      case "status":
        return structuredClone(status);
      case "transfer_setup":
        return { addresses, paired };
      case "transfer_action":
        actions.push(args);
        return;
      case "transfer_status":
        return snapshot;
    }
  });
  return {
    actions,
    update(value: unknown) {
      snapshot = value;
    },
  };
}

it("pairs separately from mirroring and stops the listener on close", async () => {
  const panel = mockTransfers();
  await render();
  expect(calls.mock.calls.some(([cmd]) => cmd.startsWith("transfer_"))).toBe(
    false,
  );
  await act(async () => clickLabel("Transfers"));
  expect(panel.actions).toEqual([]);
  panel.update({
    view: { state: "pair", qr: "data:image/svg+xml;base64,QQ==" },
  });
  await act(async () => button("Start transfers").click());
  expect(panel.actions).toEqual([
    { action: { type: "open", address: "192.168.1.25" } },
  ]);
  expect(document.querySelector(".pair-qr")).toBeTruthy();
  panel.update({ view: { state: "confirm", code: "012345", id: 12 } });
  await act(async () => {
    await vi.advanceTimersByTimeAsync(500);
  });
  expect(document.querySelector(".transfer-code")?.textContent).toBe("012345");
  panel.update({ view: { state: "ready", message: "Phone paired." } });
  await act(async () => button("Codes match").click());
  expect(panel.actions.at(-1)).toEqual({
    action: { type: "answer", id: 12, allow: true },
  });
  expect(button("Send clipboard")).toBeTruthy();
  await act(async () => clickLabel("Close transfers"));
  expect(panel.actions.at(-1)).toEqual({ action: { type: "close" } });
  expect(document.querySelector("dialog.transfers")).toBeNull();
  expect(status.stream).toBeNull();
});

it("requires a decision for an incoming clipboard and a dropped file", async () => {
  const panel = mockTransfers();
  await render();
  await act(async () => clickLabel("Transfers"));
  panel.update({
    view: {
      state: "incoming",
      id: 48,
      item: { kind: "png", size: 4096, name: null },
    },
  });
  await act(async () => button("Start transfers").click());
  expect(document.body.textContent).toContain(
    "replaces your Windows clipboard",
  );
  expect(panel.actions).toHaveLength(1);
  panel.update({ view: { state: "ready" }, dropped: "example.mov" });
  await act(async () => button("Decline").click());
  expect(panel.actions.at(-1)).toEqual({
    action: { type: "answer", id: 48, allow: false },
  });
  expect(document.body.textContent).toContain("example.mov");
  panel.update({
    view: {
      state: "offering",
      item: { kind: "file", size: 4096, name: "example.mov" },
    },
  });
  await act(async () => button("Send file").click());
  expect(panel.actions.at(-1)).toEqual({ action: { type: "sendDrop" } });
  expect(document.body.textContent).toContain("Receive from PC");
  panel.update(null);
  await act(async () => {
    await vi.advanceTimersByTimeAsync(500);
  });
  expect(document.body.textContent).toContain("Transfers stopped");
  expect(button("Start transfers")).toBeTruthy();
});

it("tracks the accepted file through progress and returns to a connected transfer panel", async () => {
  const panel = mockTransfers(undefined, true);
  await render();
  await act(async () => clickLabel("Transfers"));
  panel.update({
    view: {
      state: "incoming",
      id: 64,
      item: { kind: "file", name: "sample.mov", size: 4000 },
    },
  });
  await act(async () => button("Receive from device").click());
  expect(document.body.textContent).toContain("sample.mov");
  expect(panel.actions).toHaveLength(1);
  panel.update({
    view: {
      state: "progress",
      id: 64,
      sent: 1000,
      total: 4000,
      receiving: true,
    },
  });
  await act(async () => button("Save file").click());
  expect(panel.actions.at(-1)).toEqual({
    action: { type: "answer", id: 64, allow: true },
  });
  expect(document.querySelector("progress")?.position).toBe(0.25);
  panel.update({
    view: { state: "ready", connected: true, message: "Saved sample.mov" },
  });
  await act(async () => {
    await vi.advanceTimersByTimeAsync(300);
  });
  expect(document.querySelector("progress")).toBeNull();
  expect(document.body.textContent).toContain("Saved sample.mov");
  expect(button("Send clipboard").disabled).toBe(false);
  expect(panel.actions).toHaveLength(2);
});

it("cancels the specific active file without closing the transfers panel", async () => {
  const panel = mockTransfers();
  await render();
  await act(async () => clickLabel("Transfers"));
  panel.update({
    view: {
      state: "progress",
      id: 89,
      sent: 70000,
      total: 140000,
      receiving: true,
    },
  });
  await act(async () => button("Start transfers").click());
  expect(document.querySelector("progress")?.position).toBe(0.5);
  expect(document.body.textContent).toContain("Receiving file · 50%");
  panel.update({ view: { state: "ready", message: "Transfer cancelled." } });
  await act(async () => button("Cancel transfer").click());
  expect(panel.actions.at(-1)).toEqual({
    action: { type: "cancelFile", id: 89 },
  });
  expect(button("Send clipboard")).toBeTruthy();
});

it("remembers only a verified address and starts a paired send in one click", async () => {
  const key = "nearside.transfers.address";
  const home = "192.168.1.160";
  const panel = mockTransfers(["172.23.48.1", home], true);
  await render();
  await act(async () => clickLabel("Transfers"));
  const address = () =>
    document.querySelector<HTMLSelectElement>(".transfers select")!;
  expect(panel.actions).toEqual([]);
  act(() => {
    address().value = home;
    address().dispatchEvent(new Event("change", { bubbles: true }));
  });
  panel.update({ view: { state: "ready", connected: false }, verified: false });
  await act(async () => button("Send clipboard").click());
  expect(panel.actions).toEqual([
    { action: { type: "open", address: home } },
    { action: { type: "clipboard" } },
  ]);
  expect(localStorage.getItem(key)).toBeNull();
  panel.update({
    view: {
      state: "offering",
      connected: true,
      seconds: 61,
      item: { kind: "text", size: 6 },
    },
    verified: true,
  });
  await act(async () => {
    await vi.advanceTimersByTimeAsync(300);
  });
  expect(document.body.textContent).toContain("Tap Copy to clipboard");
  expect(document.body.textContent).toContain("Expires in 61s");
  expect(localStorage.getItem(key)).toBe(home);
  await act(async () => clickLabel("Close transfers"));
  await act(async () => clickLabel("Transfers"));
  expect(address().value).toBe(home);
  panel.update(null);
  await act(async () => button("Forget phone").click());
  await act(async () => button("Remove pairing").click());
  expect(localStorage.getItem(key)).toBeNull();
  expect(button("Start transfers")).toBeTruthy();
});

it("falls back to the current network and never reads the clipboard if quick start needs pairing", async () => {
  const key = "nearside.transfers.address";
  localStorage.setItem(key, "192.168.1.160");
  const panel = mockTransfers(["10.0.0.5", "172.23.48.1"], true);
  await render();
  await act(async () => clickLabel("Transfers"));
  panel.update({
    view: { state: "pair", qr: "data:image/svg+xml;base64,QQ==", seconds: 85 },
  });
  await act(async () => button("Send clipboard").click());
  expect(panel.actions).toEqual([
    { action: { type: "open", address: "10.0.0.5" } },
  ]);
  expect(document.body.textContent).toContain("Code expires in 85s");
  expect(localStorage.getItem(key)).toBe("192.168.1.160");
  localStorage.removeItem(key);
});
