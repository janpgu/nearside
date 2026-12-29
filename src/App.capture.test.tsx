// @vitest-environment jsdom
import { act } from "react";
import { expect, it, vi } from "vitest";
import * as recording from "./recording";
import {
  button,
  calls,
  clickLabel,
  liveMirror,
  press,
  status,
  tick,
} from "./App.harness";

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
  calls.mockImplementation(async (command) =>
    command === "status" ? structuredClone(status) : "shot.png",
  );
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

it("keeps the partial video path through a disconnect until dismissed", async () => {
  const warning =
    "Recording interrupted. Partial video saved to Videos → Nearside → clip.webm";
  vi.spyOn(recording, "record").mockImplementation(
    (_, __, done) => () => done(warning, "failed"),
  );
  await liveMirror();
  act(() => button("Record screen").click());
  status.error = "Receiver stopped. Start it again.";
  status.stream = status.token = null;
  status.attached = false;
  await tick();
  expect(document.body.textContent).toContain(status.error);
  expect(document.body.textContent).toContain(warning);
  await act(async () => vi.advanceTimersByTimeAsync(5000));
  expect(document.body.textContent).toContain(warning);
  clickLabel("Dismiss recording warning");
  expect(document.body.textContent).not.toContain(warning);
  expect(document.body.textContent).toContain(status.error);
});

it("keeps recording failures alongside live errors and temporary screenshot feedback", async () => {
  vi.spyOn(recording, "record").mockImplementation(() => {
    throw new Error("Cannot start recording.");
  });
  await liveMirror();
  status.error = "Bluetooth disconnected.";
  await tick();
  act(() => button("Record screen").click());
  mockScreenshot();
  await act(async () => press("F8", "F8"));
  expect(document.body.textContent).toContain("Cannot start recording.");
  expect(document.body.textContent).toContain(status.error);
  expect(document.body.textContent).toContain("shot.png");
  await act(async () => vi.advanceTimersByTimeAsync(4000));
  expect(document.body.textContent).not.toContain("shot.png");
  expect(document.body.textContent).toContain("Cannot start recording.");
});

it("replaces a recording warning with the next result and expires a successful save", async () => {
  vi.spyOn(recording, "record")
    .mockImplementationOnce((_, __, done) => () => done("No audio.", "failed"))
    .mockImplementationOnce(
      (_, __, done) => () =>
        done("Saved to Videos → Nearside → clip.mp4", "saved"),
    );
  await liveMirror();
  act(() => button("Record screen").click());
  clickLabel("Stop recording");
  expect(document.body.textContent).toContain("No audio.");
  act(() => button("Record screen").click());
  clickLabel("Stop recording");
  expect(document.body.textContent).not.toContain("No audio.");
  await act(async () => vi.advanceTimersByTimeAsync(3999));
  expect(document.body.textContent).toContain("clip.mp4");
  await act(async () => vi.advanceTimersByTimeAsync(1));
  expect(document.body.textContent).not.toContain("clip.mp4");
});

it("resets the audio and performance controls once when the stream changes", async () => {
  await liveMirror();
  clickLabel("Mute mirror");
  status.stream = 13;
  await tick();
  expect(
    document.querySelectorAll('[aria-label="Mirror volume"]'),
  ).toHaveLength(1);
  expect(document.querySelector('[aria-label="Mute mirror"]')).toBeTruthy();
  expect(document.querySelectorAll(".performance")).toHaveLength(1);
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
