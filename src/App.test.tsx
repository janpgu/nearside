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
    receiverPin: null,
    attached: false,
    bluetooth: false,
    connection: "",
    available: [false, false, false, false],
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
      settings: { ratio: "full", orientation: "portrait", pointer: false },
    },
  });
});

it("keeps local shortcuts local and stops on Esc", async () => {
  status.attached = true;
  status.bluetooth = true;
  status.available = [true, true, true, true];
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
  status.available = [true, true, true, true];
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
  button("Start receiver").click();
  expect(calls).toHaveBeenLastCalledWith("launch");
  expect(document.body.textContent).not.toContain("Start UxPlay…");
});

it("keeps the receiver code across retries, hides it on attach and clears it on exit", async () => {
  status.bundled = true;
  status.receiverPin = "0042";
  await render();
  expect(stage().querySelector("output")?.textContent).toBe("0042");
  expect(button("Start receiver")).toBeUndefined();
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
  expect(button("Start receiver")).toBeDefined();
  expect(document.body.textContent).not.toContain("0042");
  expect(document.body.textContent).toContain(status.error);
});
