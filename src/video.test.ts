import { expect, it } from "vitest";
import { inspectFrame } from "./video";

it("identifies Annex B key pictures, parameter sets and delta pictures", () => {
  const inspect = (...bytes: number[]) => inspectFrame(Uint8Array.from(bytes));
  expect(
    inspect(
      0,
      0,
      0,
      1,
      0x67,
      0x42,
      0xe0,
      0x1e,
      0,
      0,
      1,
      0x68,
      1,
      0,
      0,
      0,
      1,
      0x65,
      2,
    ),
  ).toEqual({ codec: "avc1.42e01e", key: true });
  expect(inspect(0, 0, 1, 6, 2, 0, 0, 1, 0x41, 7)).toEqual({
    codec: undefined,
    key: false,
  });
  expect(inspect(0, 0, 1, 0x67, 0x42)).toEqual({
    codec: undefined,
    key: false,
  });
});
