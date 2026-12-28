// @vitest-environment jsdom
import { act } from "react";
import { expect, it } from "vitest";
import {
  button,
  calls,
  clickLabel,
  liveMirror,
  press,
  stage,
  status,
  tick,
} from "./App.harness";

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
