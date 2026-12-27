// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { MirrorSize } from "./MirrorSize";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => {}) }));

it("sizes on frame changes, preserves manual zoom across polls and applies calibrated density per monitor", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("devicePixelRatio", 1.5);
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      disconnect() {}
    },
  );
  document.body.innerHTML = "<main><header></header><div></div></main>";
  const main = document.querySelector("main")!;
  const stage = { current: document.querySelector("div")! };
  const root = createRoot(document.querySelector("header")!);
  main.getBoundingClientRect = () => new DOMRect(0, 0, 500, 680);
  stage.current.getBoundingClientRect = () => new DOMRect(0, 46, 500, 520);
  const pause = vi.fn();
  const render = async (
    width: number,
    height: number,
    id = "desk",
    layout: "standard" | "borderless" | "agent" = "standard",
    fullscreen = false,
  ) =>
    act(async () => {
      root.render(
        <MirrorSize
          key={id}
          layout={layout}
          fullscreen={fullscreen}
          stream={2}
          monitor={{ id, ppi: 100 }}
          display={{ key: "phone", width, height }}
          stage={stage}
          pause={pause}
          onError={vi.fn()}
        />,
      );
    });
  const commands = vi.mocked(invoke);
  try {
    await render(1398, 2034);
    expect(commands).toHaveBeenLastCalledWith("size_window", {
      stream: 2,
      frame: { width: 1398, height: 2034, controls: 240, diagonal: 536 },
      reset: false,
    });
    await render(1398, 2034);
    expect(commands).toHaveBeenCalledOnce();
    await render(2670, 1878);
    expect(commands).toHaveBeenLastCalledWith("size_window", {
      stream: 2,
      frame: { width: 2670, height: 1878, controls: 240, diagonal: 758 },
      reset: false,
    });
    const options = document.querySelector<HTMLButtonElement>(".size-options")!;
    // jsdom provides the element but doesn't implement native modal methods.
    const dialog = document.querySelector("dialog")!;
    dialog.showModal = () => {
      dialog.open = true;
    };
    dialog.close = () => {
      dialog.open = false;
    };
    act(() => options.click());
    expect(dialog.open).toBe(true);
    expect(pause).toHaveBeenCalledOnce();
    const slider =
      document.querySelector<HTMLInputElement>("input[type=range]")!;
    const setValue = Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      "value",
    )!.set!;
    act(() => {
      setValue.call(slider, "130");
      slider.dispatchEvent(new Event("input", { bubbles: true }));
    });
    const select = document.querySelector("select")!;
    act(() => {
      select.value = "11.1";
      select.dispatchEvent(new Event("change", { bubbles: true }));
    });
    act(() =>
      document.querySelector<HTMLButtonElement>("button[type=submit]")!.click(),
    );
    expect(commands).toHaveBeenLastCalledWith("size_window", {
      stream: 2,
      frame: { width: 2670, height: 1878, controls: 240, diagonal: 1443 },
      reset: true,
    });
    expect(dialog.open).toBe(false);
    await render(2670, 1878, "other");
    expect(commands).toHaveBeenLastCalledWith("size_window", {
      stream: 2,
      frame: { width: 2670, height: 1878, controls: 240, diagonal: 1110 },
      reset: false,
    });
    await render(2670, 1878);
    act(() =>
      document.querySelector<HTMLButtonElement>(".reset-size")!.click(),
    );
    expect(commands).toHaveBeenLastCalledWith("size_window", {
      stream: 2,
      frame: { width: 2670, height: 1878, controls: 240, diagonal: 1443 },
      reset: true,
    });
    for (const [layout, controls] of [
      ["borderless", 0],
      ["agent", 28],
      ["borderless", 0],
    ] as const) {
      stage.current.getBoundingClientRect = () =>
        new DOMRect(0, controls, 500, 680 - controls);
      await render(2670, 1878, "desk", layout);
      expect(commands).toHaveBeenLastCalledWith("size_window", {
        stream: 2,
        frame: {
          width: 2670,
          height: 1878,
          controls: controls * 1.5,
          diagonal: 1443,
        },
        reset: false,
      });
    }
    commands.mockClear();
    await render(1398, 2034, "desk", "borderless", true);
    await render(2670, 1878, "wide", "borderless", true);
    expect(commands).not.toHaveBeenCalled();
    await render(2670, 1878, "wide", "borderless");
    expect(commands).toHaveBeenCalledOnce();
  } finally {
    act(() => root.unmount());
    localStorage.clear();
    vi.unstubAllGlobals();
  }
});
