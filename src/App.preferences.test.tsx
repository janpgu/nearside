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
  root,
  stage,
  status,
  tick,
} from "./App.harness";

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
  expect(
    (
      JSON.parse(localStorage.getItem("nearside.shortcuts")!) as {
        home: string;
      }
    ).home,
  ).toBe("F2");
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

it("remembers a paste layout and keeps an unavailable choice until changed", async () => {
  const id = "a".repeat(64);
  let layouts = [[id, "Italiano · qwerty"]];
  calls.mockImplementation(async (command) =>
    command === "status"
      ? structuredClone(status)
      : command === "keyboard_layouts"
        ? layouts
        : undefined,
  );
  const picker = () =>
    document.querySelector<HTMLSelectElement>('[aria-label="Paste layout"]')!;
  try {
    await liveMirror();
    clickLabel("Mirror tools");
    act(() => button("Preferences").click());
    expect(picker()).toBeNull();
    const label = Array.from(
      document.querySelectorAll(".preferences label"),
    ).find((l) => l.textContent?.includes("Use Ctrl+V"))!;
    await act(async () => label.querySelector("input")!.click());
    expect(picker().value).toBe("");
    act(() => {
      picker().value = id;
      picker().dispatchEvent(new Event("change", { bubbles: true }));
    });
    await act(async () => root.render(null));
    await render();
    await tick();
    clickLabel("Mirror tools");
    act(() => button("Preferences").click());
    expect(picker().value).toBe(id);
    expect(picker().selectedOptions[0].textContent).toBe("Italiano · qwerty");
    layouts = [];
    await act(async () => picker().focus());
    expect(picker().value).toBe(id);
    expect(picker().selectedOptions[0].disabled).toBe(true);
    clickLabel("Close preferences");
    calls.mockClear();
    act(() => press("v", "KeyV", true));
    expect(calls).toHaveBeenCalledWith("request", {
      request: {
        type: "input",
        token: 8,
        input: { type: "pasteWindows", layout: id },
      },
    });
  } finally {
    localStorage.removeItem("nearside.gestures");
  }
});
