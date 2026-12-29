// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { defaults, encoding } from "./recordOptions";
import { FrameStats } from "./video";
import { fitFrame, record } from "./recording";
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  Channel: class {
    constructor(public onmessage: () => void) {}
  },
}));

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
  vi.mocked(invoke).mockReset();
});

it("centers a rotated picture without stretching it", () => {
  const context = {
    fillRect: vi.fn(),
    drawImage: vi.fn(),
  } as unknown as CanvasRenderingContext2D;
  const source = Object.assign(document.createElement("canvas"), {
    width: 800,
    height: 400,
  });
  const target = Object.assign(document.createElement("canvas"), {
    width: 400,
    height: 800,
  });
  fitFrame(source, target, context);
  expect(context.fillRect).toHaveBeenCalledWith(0, 0, 400, 800);
  expect(context.drawImage).toHaveBeenCalledWith(source, 0, 300, 400, 200);
});

function setup(firstChunk = 1) {
  vi.useFakeTimers();
  const track = vi.fn();
  const canvas = document.createElement("canvas");
  const context = {
    fillRect: vi.fn(),
    drawImage: vi.fn(),
  } as unknown as CanvasRenderingContext2D;
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(context);
  const make = document.createElement.bind(document);
  vi.spyOn(document, "createElement").mockImplementation((tag) =>
    Object.assign(make(tag), {
      captureStream: () => ({
        getTracks: () => [{ stop: track }],
        addTrack: vi.fn(),
      }),
    }),
  );
  const recorders: Recorder[] = [];
  class Recorder {
    static isTypeSupported() {
      return true;
    }
    state = "inactive";
    onerror!: () => void;
    constructor() {
      recorders.push(this);
    }
    ondataavailable!: (event: { data: unknown }) => void;
    onstop!: () => void;
    onstart!: () => void;
    start() {
      this.state = "recording";
      this.onstart();
      this.chunk(firstChunk);
    }
    chunk(size: number) {
      this.ondataavailable({
        data: { size, arrayBuffer: async () => new ArrayBuffer(size) },
      });
    }
    stop() {
      this.state = "inactive";
      this.chunk(2);
      this.onstop();
    }
  }
  vi.stubGlobal("MediaRecorder", Recorder);
  return { track, canvas, context, recorders };
}
it("skips duplicate draws but refreshes a still recording and captures new frames immediately", async () => {
  const { canvas, context } = setup();
  const stats = new FrameStats();
  vi.mocked(invoke).mockResolvedValue("id");
  const stop = record(
    canvas,
    4,
    vi.fn(),
    undefined,
    undefined,
    defaults,
    stats,
  );
  await vi.advanceTimersByTimeAsync(200);
  expect(context.drawImage).toHaveBeenCalledTimes(1);
  stats.record(201, 200000, 0);
  await vi.advanceTimersByTimeAsync(35);
  expect(context.drawImage).toHaveBeenCalledTimes(2);
  await vi.advanceTimersByTimeAsync(300);
  expect(context.drawImage).toHaveBeenCalledTimes(3);
  expect(context.fillRect).not.toHaveBeenCalled();
  stop();
  await vi.advanceTimersByTimeAsync(500);
  expect(context.drawImage).toHaveBeenCalledTimes(3);
});

it.each([true, false])(
  "drains the last chunk in order and cleans up on write failure (%s)",
  async (fail) => {
    const { track, canvas } = setup();
    const events: string[] = [];
    vi.mocked(invoke).mockImplementation(async (name, args) => {
      events.push(name + (args instanceof ArrayBuffer ? args.byteLength : ""));
      if (name === "recording_chunk" && fail) throw new Error("disk full");
      return name === "start_recording" ? "id" : "clip.webm";
    });
    const done = vi.fn();
    const stop = record(canvas, 4, done);
    await vi.advanceTimersByTimeAsync(100);
    stop();
    stop();
    await vi.advanceTimersByTimeAsync(10);
    expect(track).toHaveBeenCalledOnce();
    expect(invoke).toHaveBeenLastCalledWith("finish_recording", {
      id: "id",
      failed: fail,
    });
    expect(events).toEqual([
      "start_recording",
      "recording_chunk1",
      ...(fail ? [] : ["recording_chunk2"]),
      "finish_recording",
    ]);
    expect(done).toHaveBeenCalledExactlyOnceWith(
      (fail ? "disk full. Partial video saved" : "Saved") +
        " to Videos → Nearside → clip.webm",
      fail ? "failed" : "saved",
    );
  },
);
it("reports a rejected recording start as a failure without a file", async () => {
  const { canvas, track } = setup();
  vi.mocked(invoke).mockRejectedValueOnce(
    new Error("Cannot create recording in Videos."),
  );
  const done = vi.fn();
  record(canvas, 4, done);
  await vi.advanceTimersByTimeAsync(1);
  expect(track).toHaveBeenCalledOnce();
  expect(done).toHaveBeenCalledExactlyOnceWith(
    "Cannot create recording in Videos.",
    "failed",
  );
});

it("does not capture a replacement stream if disconnected during startup", async () => {
  const { canvas } = setup();
  const done = vi.fn();
  const stop = record(canvas, 5, done);
  stop();
  await vi.advanceTimersByTimeAsync(10);
  expect(vi.mocked(invoke).mock.calls.map(([name]) => name)).toEqual([
    "start_recording",
    "finish_recording",
  ]);
  expect(done).toHaveBeenCalledOnce();
});

it("finishes once and releases the encoder if a later frame cannot be drawn", async () => {
  const { track, canvas, context } = setup();
  const done = vi.fn();
  const stop = record(canvas, 4, done);
  await vi.advanceTimersByTimeAsync(10);
  vi.mocked(context.drawImage).mockImplementation(() => {
    throw new Error("context lost");
  });
  await vi.advanceTimersByTimeAsync(200);
  stop();
  expect(context.drawImage).toHaveBeenCalledTimes(2);
  expect(track).toHaveBeenCalledOnce();
  expect(done).toHaveBeenCalledExactlyOnceWith(
    expect.stringContaining("Cannot draw"),
    "failed",
  );
  expect(vi.mocked(invoke).mock.calls.map(([name]) => name)).toEqual([
    "start_recording",
    "recording_chunk",
    "recording_chunk",
    "finish_recording",
  ]);
  expect(vi.getTimerCount()).toBe(0);
});

it("rejects oversized encoder output before copying it into the write queue", async () => {
  const { track, canvas } = setup(16 * 1024 * 1024 + 1);
  const done = vi.fn();
  record(canvas, 4, done);
  await vi.advanceTimersByTimeAsync(100);
  expect(track).toHaveBeenCalledOnce();
  expect(vi.getTimerCount()).toBe(0);
  expect(done).toHaveBeenCalledExactlyOnceWith(
    expect.stringContaining("Storage could not keep up"),
    "failed",
  );
  expect(vi.mocked(invoke).mock.calls.map(([name]) => name)).toEqual([
    "start_recording",
    "finish_recording",
  ]);
});

it("keeps the bytes before an overflow but nothing after the gap", async () => {
  const { canvas, recorders } = setup();
  const done = vi.fn();
  vi.mocked(invoke).mockImplementation(async (name) =>
    name === "start_recording" ? "id" : "clip.webm",
  );
  record(canvas, 4, done);
  await vi.advanceTimersByTimeAsync(10);
  recorders[0].chunk(16 * 1024 * 1024 + 1);
  await vi.advanceTimersByTimeAsync(10);
  expect(
    vi
      .mocked(invoke)
      .mock.calls.filter(([name]) => name === "recording_chunk")
      .map(([, bytes]) => (bytes as ArrayBuffer).byteLength),
  ).toEqual([1]);
  expect(done).toHaveBeenCalledExactlyOnceWith(
    "Recording stopped. Storage could not keep up. Partial video saved to Videos → Nearside → clip.webm",
    "failed",
  );
});

it("reports the first failure when saving the tail also fails", async () => {
  const { canvas, recorders } = setup();
  const done = vi.fn();
  vi.mocked(invoke).mockImplementation(async (name, args) => {
    if (args instanceof ArrayBuffer && args.byteLength === 2)
      throw "Recording interrupted. Check available disk space.";
    if (name === "finish_recording") throw "Cannot finish recording.";
    return "id";
  });
  record(canvas, 4, done);
  await vi.advanceTimersByTimeAsync(10);
  recorders[0].onerror();
  await vi.advanceTimersByTimeAsync(10);
  expect(done).toHaveBeenCalledExactlyOnceWith(
    "Recording interrupted by the video encoder.",
    "failed",
  );
});

function stubAudio() {
  vi.stubGlobal(
    "AudioContext",
    class {
      currentTime = 0;
      resume = vi.fn(async () => {});
      close = vi.fn(async () => {});
      createMediaStreamDestination = () => ({
        stream: { getAudioTracks: () => [{}] },
      });
    },
  );
}

it.each([
  [{ code: "ended" }, false, "Saved to Videos → Nearside → clip.webm"],
  [
    { code: "failed", message: "Cannot capture mirror audio." },
    true,
    "Cannot capture mirror audio. Partial video saved to Videos → Nearside → clip.webm",
  ],
])(
  "saves the tail when audio stops with %j",
  async (error, failed, message) => {
    const { canvas } = setup();
    stubAudio();
    let reject!: (error: unknown) => void;
    let reads = 0;
    vi.mocked(invoke).mockImplementation((name) => {
      if (name === "audio_chunk" && reads++)
        return new Promise((_, r) => (reject = r));
      return Promise.resolve(
        name === "audio_chunk"
          ? new ArrayBuffer(0)
          : name === "start_recording"
            ? "id"
            : "clip.webm",
      );
    });
    const done = vi.fn();
    record(canvas, 4, done, undefined, undefined, { ...defaults, audio: true });
    await vi.advanceTimersByTimeAsync(10);
    expect(done).not.toHaveBeenCalled();
    reject(error);
    await vi.advanceTimersByTimeAsync(10);
    expect(
      vi
        .mocked(invoke)
        .mock.calls.filter(([name]) => name === "recording_chunk")
        .map(([, bytes]) => (bytes as ArrayBuffer).byteLength),
    ).toEqual([1, 2]);
    expect(invoke).toHaveBeenLastCalledWith("finish_recording", {
      id: "id",
      failed,
    });
    expect(done).toHaveBeenCalledExactlyOnceWith(
      message,
      failed ? "failed" : "saved",
    );
  },
);

it.each([
  [{ code: "ended" }, false, "Recording stopped before the first frame."],
  [{ code: "failed", message: "No audio." }, true, "No audio."],
])(
  "finishes without a file if audio never starts: %j",
  async (error, failed, message) => {
    const { canvas, recorders } = setup();
    stubAudio();
    vi.mocked(invoke).mockImplementation(async (name) => {
      if (name === "audio_chunk") throw error;
      return name === "start_recording" ? "id" : null;
    });
    const done = vi.fn();
    record(canvas, 4, done, undefined, undefined, { ...defaults, audio: true });
    await vi.advanceTimersByTimeAsync(10);
    expect(recorders).toHaveLength(0);
    expect(invoke).toHaveBeenLastCalledWith("finish_recording", {
      id: "id",
      failed,
    });
    expect(done).toHaveBeenCalledExactlyOnceWith(message, "failed");
  },
);

function closeWindow() {
  const args = vi.mocked(invoke).mock.calls[0][1] as {
    stop: { onmessage: () => void };
  };
  args.stop.onmessage();
}

it("waits for the final IPC write on window close, even after a second stop", async () => {
  const { canvas, track } = setup();
  const done = vi.fn();
  const saving = vi.fn();
  let unblock!: () => void;
  const blocked = new Promise<void>((resolve) => {
    unblock = resolve;
  });
  vi.mocked(invoke).mockImplementation(async (name, args) => {
    if (args instanceof ArrayBuffer && args.byteLength === 2) await blocked;
    return name === "start_recording" ? "id" : "clip.webm";
  });
  const stop = record(canvas, 4, done, saving);
  await vi.advanceTimersByTimeAsync(10);
  closeWindow();
  stop();
  await vi.advanceTimersByTimeAsync(1000);
  expect(track).toHaveBeenCalledOnce();
  expect(saving).toHaveBeenCalledOnce();
  expect(done).not.toHaveBeenCalled();
  expect(vi.mocked(invoke).mock.calls.map(([name]) => name)).toEqual([
    "start_recording",
    "recording_chunk",
    "recording_chunk",
  ]);
  unblock();
  await vi.advanceTimersByTimeAsync(1);
  expect(invoke).toHaveBeenLastCalledWith("finish_recording", {
    id: "id",
    failed: false,
  });
  expect(done).toHaveBeenCalledOnce();
});

it("honors a native close signal before the start reply arrives", async () => {
  const { canvas, track } = setup();
  vi.mocked(invoke).mockResolvedValueOnce("id");
  const done = vi.fn();
  record(canvas, 1, done);
  closeWindow();
  await vi.advanceTimersByTimeAsync(1);
  expect(track).toHaveBeenCalledOnce();
  expect(invoke).toHaveBeenCalledTimes(2);
  expect(invoke).toHaveBeenLastCalledWith("finish_recording", {
    id: "id",
    failed: false,
  });
  expect(done).toHaveBeenCalledOnce();
});

it("waits for encoder startup even when the writer takes over 600 ms", async () => {
  const { canvas } = setup();
  let open!: () => void;
  vi.mocked(invoke).mockReturnValueOnce(
    new Promise((resolve) => {
      open = () => resolve("id");
    }),
  );
  const ready = vi.fn();
  const stop = record(canvas, 1, vi.fn(), undefined, ready);
  await vi.advanceTimersByTimeAsync(800);
  expect(ready).not.toHaveBeenCalled();
  open();
  await vi.advanceTimersByTimeAsync(1);
  expect(ready).toHaveBeenCalledOnce();
  stop();
  await vi.advanceTimersByTimeAsync(1);
});

it("checks requested codecs and never silently substitutes WebM for MP4", () => {
  setup();
  expect(
    encoding({ ...defaults, format: "mp4", quality: "high", audio: true }),
  ).toMatchObject({
    mimeType: expect.stringContaining("mp4a"),
    videoBitsPerSecond: 12000000,
  });
  vi.spyOn(MediaRecorder, "isTypeSupported").mockImplementation((type) =>
    type.startsWith("video/webm"),
  );
  expect(() => encoding({ ...defaults, format: "mp4" })).toThrow(
    "MP4 unavailable",
  );
  expect(encoding(defaults).videoBitsPerSecond).toBe(6000000);
});
it("defaults to video only with no loopback requests", async () => {
  const { canvas } = setup();
  const stop = record(canvas, 4, vi.fn());
  await vi.advanceTimersByTimeAsync(1);
  expect(invoke).toHaveBeenCalledWith(
    "start_recording",
    expect.objectContaining({ audio: false }),
  );
  expect(
    vi.mocked(invoke).mock.calls.some(([call]) => call === "audio_chunk"),
  ).toBe(false);
  stop();
  await vi.advanceTimersByTimeAsync(1);
});
