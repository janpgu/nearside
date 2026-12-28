// @vitest-environment jsdom
import { act } from "react";
import { expect, it, vi } from "vitest";
import {
  button,
  calls,
  clickLabel,
  press,
  render,
  stage,
  status,
  tick,
} from "./App.harness";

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
