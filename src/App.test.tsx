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

it("keeps local shortcuts local and stops on Esc or blur", async () => {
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
  calls.mockClear();
  window.dispatchEvent(new Event("blur"));
  expect(calls).toHaveBeenCalledWith("request", {
    request: { type: "disable" },
  });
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
