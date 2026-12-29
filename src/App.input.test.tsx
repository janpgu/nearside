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

async function startDrag(mode: "touch" | "pointer" | "precise") {
  status.activeSettings = { mode, orientation: "portrait", ratio: "full" };
  await liveMirror();
  stage().setPointerCapture = vi.fn();
  pointer("pointerdown", 40, 100);
}

function pointer(type: string, x: number, time: number) {
  const event = new PointerEvent(type, {
    clientX: x,
    clientY: 120,
    button: 0,
    buttons: type === "pointerup" ? 0 : 1,
    isPrimary: true,
    pointerId: 1,
    bubbles: true,
  });
  Object.defineProperty(event, "timeStamp", { value: time });
  stage().dispatchEvent(event);
}

it.each(["touch", "pointer", "precise"] as const)(
  "finishes a fast %s drag at the release position exactly once",
  async (mode) => {
    await startDrag(mode);
    pointer("pointermove", 50, 120);
    pointer("pointermove", 70, 125);
    pointer("pointerup", 100, 127);
    pointer("lostpointercapture", 100, 128);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(40);
    });
    expect(sentInputs()).toEqual([
      { type: "down", point: { x: 60, y: 180 } },
      { type: "move", point: { x: 75, y: 180 } },
      { type: "move", point: { x: 150, y: 180 } },
      { type: "up" },
    ]);
  },
);

it("sends a final move only when the release position changed", async () => {
  await startDrag("precise");
  pointer("pointerup", 40, 110);
  pointer("pointerdown", 40, 200);
  pointer("pointermove", 50, 230);
  pointer("pointerup", 50, 240);
  pointer("pointerdown", 40, 300);
  pointer("pointerup", 60, 310);
  expect(sentInputs()).toEqual([
    { type: "down", point: { x: 60, y: 180 } },
    { type: "up" },
    { type: "down", point: { x: 60, y: 180 } },
    { type: "move", point: { x: 75, y: 180 } },
    { type: "up" },
    { type: "down", point: { x: 60, y: 180 } },
    { type: "move", point: { x: 90, y: 180 } },
    { type: "up" },
  ]);
});

it.each(["pointercancel", "lostpointercapture", "blur", "Escape"])(
  "abandons queued drag movement on %s",
  async (event) => {
    await startDrag("precise");
    pointer("pointermove", 50, 120);
    pointer("pointermove", 70, 125);
    calls.mockClear();
    if (event === "blur") {
      act(() => {
        window.dispatchEvent(new Event("blur"));
      });
      act(() => {
        window.dispatchEvent(new Event("focus"));
      });
      expect(calls).toHaveBeenLastCalledWith("request", {
        request: { type: "blur" },
      });
    } else if (event === "Escape") {
      press("Escape", "Escape");
      expect(calls).toHaveBeenLastCalledWith("request", {
        request: { type: "disable" },
      });
    } else {
      pointer(event, 70, 126);
      expect(sentInputs()).toEqual([{ type: "leave" }]);
    }
    calls.mockClear();
    pointer("pointerup", 100, 127);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(40);
    });
    expect(calls).not.toHaveBeenCalled();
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

function sentInputs() {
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
    expect(sentInputs()).toEqual([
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
  expect(sentInputs()).toEqual([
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
  expect(sentInputs()).toEqual([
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

it("types Windows text only on an opted-in, focused mirror and keeps phone paste", async () => {
  localStorage.setItem(
    "nearside.gestures",
    JSON.stringify({
      speed: 1,
      swipe: true,
      reverse: false,
      windowsPaste: true,
    }),
  );
  status.attached = status.bluetooth = true;
  status.available[3] = true;
  status.token = 8;
  await render();
  localStorage.removeItem("nearside.gestures");
  calls.mockClear();
  const paste = (options: KeyboardEventInit) =>
    stage().dispatchEvent(
      new KeyboardEvent("keydown", {
        code: "KeyV",
        key: "v",
        ctrlKey: true,
        bubbles: true,
        ...options,
      }),
    );
  paste({});
  paste({ repeat: true });
  paste({ shiftKey: true });
  paste({ altKey: true });
  expect(calls.mock.calls).toEqual(
    [{ type: "pasteWindows" }, { type: "edit", paste: true }].map((input) => [
      "request",
      { request: { type: "input", token: 8, input } },
    ]),
  );
  act(() => {
    window.dispatchEvent(new Event("blur"));
  });
  calls.mockClear();
  paste({});
  expect(calls).not.toHaveBeenCalled();
});

it.each([
  ["v", "KeyV", true, { type: "pasteWindows" }],
  ["c", "KeyC", true, { type: "edit", paste: false }],
  ["a", "KeyA", false, { type: "key", code: "KeyA", shift: false }],
] as const)(
  "sends the final Precise position before %s between mouse updates",
  async (key, code, ctrl, expected) => {
    localStorage.setItem(
      "nearside.gestures",
      JSON.stringify({
        speed: 1,
        swipe: true,
        reverse: false,
        windowsPaste: true,
      }),
    );
    try {
      await liveMirror();
    } finally {
      localStorage.removeItem("nearside.gestures");
    }
    const hover = (x: number, time: number) => {
      const event = new PointerEvent("pointermove", {
        clientX: x,
        clientY: 120,
        isPrimary: true,
        bubbles: true,
      });
      Object.defineProperty(event, "timeStamp", { value: time });
      stage().dispatchEvent(event);
    };
    hover(40, 100);
    hover(100, 110);
    hover(180, 120);
    press(key, code, ctrl);
    await act(async () => vi.advanceTimersByTimeAsync(40));
    expect(sentInputs()).toEqual([
      { type: "move", point: { x: 60, y: 180 } },
      { type: "move", point: { x: 270, y: 180 } },
      expected,
    ]);
  },
);
