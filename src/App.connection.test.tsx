// @vitest-environment jsdom
import { act, Profiler } from "react";
import { expect, it, vi } from "vitest";
import {
  button,
  calls,
  clickLabel,
  render,
  root,
  stage,
  status,
  tick,
} from "./App.harness";
import { App } from "./App";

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
