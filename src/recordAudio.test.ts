import { afterEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { AudioTimeline, MirrorAudio } from "./recordAudio";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

afterEach(() => {
  vi.unstubAllGlobals();
  vi.mocked(invoke).mockReset();
});

const CHUNK = 441;
const seconds = (frames: number) => frames / 44100;

function steady(timeline: AudioTimeline, from: number, chunks: number) {
  let end = 0;
  for (let i = 0; i < chunks; i++) {
    const now = from + i * 0.01;
    const place = timeline.place(now, CHUNK);
    if (place) end = place.start + seconds(CHUNK - place.skip) - now;
  }
  return end;
}

it("plays steady chunks back to back", () => {
  const timeline = new AudioTimeline();
  let next = 0.035;
  for (let i = 0; i < 100; i++) {
    const place = timeline.place(i * 0.01, CHUNK)!;
    expect(place.skip).toBe(0);
    expect(place.start).toBeCloseTo(next);
    next = place.start + 0.01;
  }
});

it("keeps a short delay without trimming it", () => {
  const timeline = new AudioTimeline();
  const lead = steady(timeline, 0, 10);
  const place = timeline.place(0.16, 7 * CHUNK)!;
  expect(place.skip).toBe(0);
  expect(place.start).toBeCloseTo(0.195);
  expect(steady(timeline, 0.17, 100)).toBeLessThan(lead + 0.07);
});

it.each([0.25, 1, 9])(
  "realigns after a %d second stall and stays aligned",
  (stall) => {
    const timeline = new AudioTimeline();
    steady(timeline, 0, 10);
    const now = 0.1 + stall;
    // One chunk was in flight. Rust returns at most the newest 250 ms.
    timeline.place(now, CHUNK);
    const place = timeline.place(now + 0.002, 25 * CHUNK)!;
    const end = place.start + seconds(25 * CHUNK - place.skip);
    expect(end - now).toBeLessThan(0.065);
    expect(steady(timeline, now + 0.01, 500)).toBeLessThan(0.065);
  },
);

it("never overlaps audio or exceeds the lead when chunks burst", () => {
  const timeline = new AudioTimeline();
  let end = 0;
  for (let i = 0; i < 40; i++) {
    const place = timeline.place(1, CHUNK);
    if (!place) continue;
    expect(place.start).toBeGreaterThanOrEqual(end);
    end = place.start + seconds(CHUNK - place.skip);
    expect(end - 1).toBeLessThanOrEqual(0.1201);
  }
  // Drains to the target instead of hovering at the limit.
  expect(steady(timeline, 1.01, 100)).toBeLessThan(0.065);
});

it("corrects clock drift without ending a long recording", () => {
  const timeline = new AudioTimeline();
  for (let i = 0; i < 200_000; i++) {
    const now = i * 0.00999;
    const place = timeline.place(now, CHUNK);
    if (place)
      expect(
        place.start + seconds(CHUNK - place.skip) - now,
      ).toBeLessThanOrEqual(0.1201);
  }
});

it("fails if the audio clock never resumes", () => {
  const timeline = new AudioTimeline();
  expect(() => {
    for (let i = 0; i < 1000; i++) timeline.place(1, CHUNK);
  }).toThrow("fell behind");
});

function stubContext() {
  const played: { start: number; samples: number[] }[] = [];
  const context = {
    currentTime: 1,
    resume: vi.fn(async () => {}),
    close: vi.fn(async () => {}),
    createMediaStreamDestination: () => ({
      stream: { getAudioTracks: () => ["mirror"] },
    }),
    createBuffer: (channels: number, length: number) => {
      const data = Array.from(
        { length: channels },
        () => new Float32Array(length),
      );
      return { getChannelData: (i: number) => data[i] };
    },
    createBufferSource: () => ({
      buffer: null as null | { getChannelData(i: number): Float32Array },
      connect: vi.fn(),
      start(start: number) {
        played.push({ start, samples: [...this.buffer!.getChannelData(1)] });
      },
    }),
  };
  vi.stubGlobal(
    "AudioContext",
    vi.fn(function () {
      return context;
    }),
  );
  return { played, context };
}

it("plays the newest part of a backlog and ignores empty chunks", async () => {
  const { played } = stubContext();
  // The right channel holds each frame's position in the batch.
  const batch = new Int16Array(25 * CHUNK * 2);
  for (let i = 0; i < batch.length / 2; i++) batch[2 * i + 1] = i;
  vi.mocked(invoke)
    .mockResolvedValueOnce(new ArrayBuffer(0))
    .mockResolvedValueOnce(batch.buffer)
    .mockRejectedValueOnce({ code: "ended" });
  const media = { addTrack: vi.fn() };
  const ended = vi.fn();
  await new MirrorAudio().attach("id", media as unknown as MediaStream, ended);
  await vi.waitFor(() => expect(ended).toHaveBeenCalledExactlyOnceWith());
  expect(media.addTrack).toHaveBeenCalledExactlyOnceWith("mirror");
  expect(played).toHaveLength(1);
  expect(played[0].start).toBeCloseTo(1.035);
  expect(seconds(played[0].samples.length)).toBeCloseTo(0.025, 3);
  expect(played[0].samples.at(-1)).toBeCloseTo((25 * CHUNK - 1) / 32768);
});

it("reports a capture failure by its message and stays quiet once closed", async () => {
  stubContext();
  const failure = { code: "failed", message: "Cannot capture mirror audio." };
  const media = { addTrack: vi.fn() } as unknown as MediaStream;
  vi.mocked(invoke)
    .mockResolvedValueOnce(new ArrayBuffer(0))
    .mockRejectedValueOnce(failure);
  const ended = vi.fn();
  await new MirrorAudio().attach("id", media, ended);
  await vi.waitFor(() =>
    expect(ended).toHaveBeenCalledExactlyOnceWith(failure.message),
  );

  let reject!: (error: unknown) => void;
  vi.mocked(invoke)
    .mockResolvedValueOnce(new ArrayBuffer(0))
    .mockReturnValueOnce(new Promise((_, r) => (reject = r)));
  const closed = vi.fn();
  const audio = new MirrorAudio();
  await audio.attach("id", media, closed);
  audio.close();
  reject(failure);
  await new Promise((resolve) => setTimeout(resolve));
  expect(closed).not.toHaveBeenCalled();
});
