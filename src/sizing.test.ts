import { expect, it } from "vitest";
import { duoScreen, inches } from "./sizing";

it("follows both Duo displays in either orientation and at reduced AirPlay resolutions", () => {
  for (const [width, height] of [
    [1398, 2034],
    [2034, 1398],
    [740, 1080],
    [1100, 1600],
  ]) {
    const display = { key: "test", width, height };
    expect(duoScreen(display)).toBe("outer");
    expect(inches("duo", display)).toBe(5.36);
  }
  for (const [width, height] of [
    [1878, 2670],
    [2670, 1878],
    [1080, 760],
  ]) {
    const display = { key: "test", width, height };
    expect(duoScreen(display)).toBe("inner");
    expect(inches("duo", display)).toBe(7.58);
  }
});

it("leaves ambiguous frame sizes to the user's choice", () => {
  for (const [width, height] of [
    [695, 1000],
    [1920, 1080],
    [1536, 2048],
    [1179, 2556],
  ]) {
    const display = { key: "test", width, height };
    expect(duoScreen(display)).toBeNull();
    expect(inches("duo", display)).toBeNull();
    expect(inches("inner", display)).toBe(7.58);
    expect(inches("10.86", display)).toBe(10.86);
    expect(inches("6.27", display)).toBe(6.27);
    expect(inches("fit", display)).toBeNull();
    expect(inches("12345", display)).toBeNull();
  }
});
