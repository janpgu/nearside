// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { PreciseWheel, ScrollGesture } from "./wheel";

beforeEach(() => {
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

it("paces a burst, including turns inside the old 30 ms cutoff", () => {
  const wheel = new PreciseWheel();
  const times: number[] = [];
  const step = () => times.push(performance.now());
  wheel.push(100, 0, step);
  vi.advanceTimersByTime(4);
  wheel.push(100, 0, step);
  vi.advanceTimersByTime(5);
  wheel.push(200, 0, step);
  expect(times).toEqual([0]);
  vi.advanceTimersByTime(100);
  expect(times).toEqual([0, 16, 32, 48]);
});

it("combines fractional motion and respects line and page units", () => {
  const wheel = new PreciseWheel();
  const step = vi.fn();
  for (let i = 0; i < 10; i++) {
    wheel.push(10, WheelEvent.DOM_DELTA_PIXEL, step);
    vi.advanceTimersByTime(20);
  }
  expect(step.mock.calls).toEqual([[true]]);
  wheel.push(-3, WheelEvent.DOM_DELTA_LINE, step);
  wheel.push(-1, WheelEvent.DOM_DELTA_PAGE, step);
  vi.advanceTimersByTime(100);
  expect(step.mock.calls).toEqual([[true], [false], [false], [false], [false]]);
});

it("clears the previous direction on reversal and stale fractions after idle", () => {
  const wheel = new PreciseWheel();
  const step = vi.fn();
  wheel.push(400, 0, step);
  wheel.push(-100, 0, step);
  vi.advanceTimersByTime(100);
  wheel.push(-40, 0, step);
  vi.advanceTimersByTime(150);
  wheel.push(-40, 0, step);
  expect(step.mock.calls).toEqual([[true], [false]]);
});

it("bounds the tail and cancels outstanding steps", () => {
  const wheel = new PreciseWheel();
  const step = vi.fn();
  wheel.push(1e6, 0, step);
  vi.advanceTimersByTime(1000);
  expect(step).toHaveBeenCalledTimes(5);
  wheel.push(300, 0, step);
  wheel.reset();
  vi.advanceTimersByTime(100);
  expect(step).toHaveBeenCalledTimes(6);
});

it("recognizes one horizontal swipe per burst and rejects vertical drift", () => {
  const motion = new ScrollGesture();
  expect(motion.classify(65, 8, 0)).toBeUndefined();
  expect(motion.classify(70, 5, 0)).toBe("left");
  expect(motion.classify(250, 1, 0)).toBeUndefined();
  expect(motion.classify(0, 40, 0)).toBeUndefined();
  vi.advanceTimersByTime(250);
  expect(motion.classify(-4, 0, 1)).toBe("right");
  motion.reset();
  expect(motion.classify(10, 15, 0)).toBe("vertical");
  expect(motion.classify(300, 0, 0)).toBeUndefined();
});
