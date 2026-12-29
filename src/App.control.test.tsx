// @vitest-environment jsdom
import { act } from "react";
import { expect, it, vi } from "vitest";
import {
  button,
  calls,
  clickLabel,
  liveMirror,
  press,
  render,
  stage,
  status,
  tick,
} from "./App.harness";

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

it("lets Precise users correct triple pointer travel and switch back", async () => {
  status.bluetooth = true;
  const initial = {
    mode: "precise",
    orientation: "portrait",
    ratio: "full",
  } as const;
  status.activeSettings = initial;
  await liveMirror();
  for (const enabled of [true, false]) {
    clickLabel("Control settings");
    const box = document.querySelector<HTMLInputElement>(
      'dialog[aria-label="Control settings"] input[type="checkbox"]',
    )!;
    expect(box.checked).toBe(!enabled);
    act(() => box.click());
    act(() => button("Apply changes").click());
    const settings = { ...initial, correctTripleTravel: enabled };
    expect(calls).toHaveBeenLastCalledWith("request", {
      request: { type: "configure", ticket: 1, token: 8, settings },
    });
    status.activeSettings = settings;
    await tick();
  }
  clickLabel("Control settings");
  const mode = document.querySelector<HTMLSelectElement>(
    '[aria-label="Input mode"]',
  )!;
  act(() => {
    mode.value = "pointer";
    mode.dispatchEvent(new Event("change", { bubbles: true }));
  });
  expect(document.body.textContent).not.toContain("Correct 3× pointer travel");
});
