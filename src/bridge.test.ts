import { expect, it } from "vitest";

import requestExamples from "../tests/contract/requests.json";
import statusExamples from "../tests/contract/statuses.json";
import type { Input, Request, Settings, SideAction, Status } from "./bridge";

// Rust checks the same JSON files in control.rs and controller/contract.rs. An
// import widens literals to string, so repeat the examples with their types.
const requests: Request[] = [
  { type: "startReceiver" },
  { type: "stopReceiver" },
  { type: "forget" },
  { type: "blur" },
  { type: "pause" },
  { type: "disable" },
  { type: "forgetDevice", ticket: 2 },
  { type: "reverse", ticket: 2 },
  { type: "bluetooth", start: true },
  { type: "videoFailed", stream: 12 },
  { type: "volume", stream: 12, percent: 100 },
  { type: "picture", stream: 12, inner: false, width: 1100, height: 1600 },
  {
    type: "layout",
    area: { x: 0, y: 87, width: 870, height: 900 },
    viewport: { x: 0, y: 0, width: 870, height: 1194 },
  },
  {
    type: "layout",
    revision: 7,
    area: { x: 0, y: 87, width: 870, height: 900 },
    viewport: { x: 0, y: 0, width: 870, height: 1194 },
  },
  { type: "edge", side: "left", token: 3, revision: 7 },
  { type: "edge", side: "right", token: 3, revision: 7 },
  {
    type: "enable",
    ticket: 2,
    settings: { mode: "touch", orientation: "portrait", ratio: "full" },
  },
  {
    type: "enable",
    ticket: 2,
    settings: { mode: "pointer", orientation: "topLeft", ratio: "tall" },
  },
  {
    type: "configure",
    ticket: 2,
    token: 3,
    settings: {
      mode: "precise",
      orientation: "topRight",
      ratio: "wide",
      correctTripleTravel: true,
    },
  },
  {
    type: "configure",
    ticket: 2,
    token: 3,
    settings: { mode: "precise", orientation: "upsideDown", ratio: "classic" },
  },
  { type: "input", token: 3, input: { type: "up" } },
  {
    type: "input",
    revision: 7,
    token: 3,
    input: { type: "down", point: { x: 60, y: 180 } },
  },
  {
    type: "input",
    revision: 7,
    token: 3,
    input: { type: "move", point: { x: -4, y: 180 } },
  },
  { type: "input", revision: 7, token: 3, input: { type: "up" } },
  { type: "input", revision: 7, token: 3, input: { type: "leave" } },
  {
    type: "input",
    revision: 7,
    token: 3,
    input: { type: "side", point: { x: 60, y: 180 }, action: "home" },
  },
  {
    type: "input",
    revision: 7,
    token: 3,
    input: { type: "side", point: { x: 60, y: 180 }, action: "switcher" },
  },
  {
    type: "input",
    revision: 7,
    token: 3,
    input: { type: "side", point: { x: 60, y: 180 }, action: "back" },
  },
  {
    type: "input",
    revision: 7,
    token: 3,
    input: { type: "side", point: { x: 60, y: 180 }, action: "forward" },
  },
  {
    type: "input",
    revision: 7,
    token: 3,
    input: { type: "swipe", point: { x: 60, y: 180 }, right: true },
  },
  {
    type: "input",
    revision: 7,
    token: 3,
    input: { type: "wheel", point: { x: 60, y: 180 }, down: false },
  },
  {
    type: "input",
    revision: 7,
    token: 3,
    input: { type: "key", code: "KeyA", shift: false },
  },
  {
    type: "input",
    revision: 7,
    token: 3,
    input: { type: "key", code: "KeyA", shift: true, alt: "left" },
  },
  {
    type: "input",
    revision: 7,
    token: 3,
    input: { type: "key", code: "Digit2", shift: false, alt: "right" },
  },
  {
    type: "input",
    revision: 7,
    token: 3,
    input: { type: "pasteWindows" },
  },
  {
    type: "input",
    revision: 7,
    token: 3,
    input: { type: "pasteWindows", layout: "us" },
  },
  {
    type: "input",
    revision: 7,
    token: 3,
    input: { type: "edit", paste: true },
  },
  {
    type: "input",
    revision: 7,
    token: 3,
    input: { type: "home", twice: false },
  },
];

const idle: Status = {
  updates: false,
  clickThrough: false,
  receiverPin: null,
  stream: null,
  recovering: false,
  standby: false,
  display: null,
  monitor: null,
  remembered: false,
  profileCount: 0,
  activeSettings: null,
  savedSettings: null,
  attached: false,
  layoutPending: false,
  bluetooth: false,
  connection: "",
  sentMode: null,
  available: [false, false, false, false, false],
  ticket: 0,
  token: null,
  error: null,
  agent: null,
};
const statuses: Status[] = [
  idle,
  {
    ...idle,
    receiverPin: "0042",
    stream: 12,
    recovering: true,
    standby: true,
    monitor: { id: "DISPLAY1-1920x1080", ppi: null },
    error: "Receiver stopped.",
    agent: {
      launcher: null,
      remaining: null,
      activity: null,
      id: 4,
      code: null,
      access: null,
      frame: null,
    },
  },
  {
    ...idle,
    stream: 12,
    display: { key: "phone", width: 1100, height: 1600, revision: 7 },
    attached: true,
    agent: {
      launcher: null,
      remaining: 600,
      activity: null,
      id: 5,
      code: null,
      access: "view",
      frame: null,
    },
  },
  {
    updates: true,
    clickThrough: true,
    receiverPin: "0042",
    stream: 12,
    recovering: true,
    standby: true,
    display: { key: "phone", width: 1100, height: 1600, revision: 7 },
    monitor: { id: "DISPLAY1-1920x1080", ppi: 92 },
    remembered: true,
    profileCount: 2,
    activeSettings: { mode: "touch", orientation: "portrait", ratio: "full" },
    savedSettings: {
      mode: "precise",
      orientation: "topRight",
      ratio: "wide",
      correctTripleTravel: true,
    },
    attached: true,
    layoutPending: true,
    bluetooth: true,
    connection: "Connected.",
    sentMode: "touch",
    available: [true, false, true, false, true],
    ticket: 2,
    token: 3,
    error: "Receiver stopped.",
    agent: {
      launcher: { name: "Test.exe", digest: "abc123" },
      remaining: 600,
      activity: "Typing",
      id: 6,
      code: "123456",
      access: "control",
      frame: { id: 19, revision: 7, width: 1100, height: 1600 },
    },
  },
];

// The argument must name every member of the union.
const members = <T extends string>(all: Record<T, true>) =>
  Object.keys(all).sort();
const distinct = (values: (string | null | undefined)[]) =>
  [...new Set(values.filter((value) => value != null))].sort();

it("sends the requests that Rust accepts", () => {
  expect(requests).toStrictEqual(requestExamples);
});

it("reads the statuses that Rust reports", () => {
  expect(statuses).toStrictEqual(statusExamples);
});

it("has an example of every request, input and enum value", () => {
  expect(distinct(requests.map((r) => r.type))).toEqual(
    members<Request["type"]>({
      startReceiver: true,
      stopReceiver: true,
      forget: true,
      blur: true,
      pause: true,
      disable: true,
      forgetDevice: true,
      reverse: true,
      bluetooth: true,
      videoFailed: true,
      volume: true,
      picture: true,
      layout: true,
      edge: true,
      enable: true,
      configure: true,
      input: true,
    }),
  );
  const inputs = requests.flatMap((r) => (r.type === "input" ? r.input : []));
  expect(distinct(inputs.map((i) => i.type))).toEqual(
    members<Input["type"]>({
      up: true,
      down: true,
      move: true,
      leave: true,
      side: true,
      swipe: true,
      wheel: true,
      key: true,
      edit: true,
      pasteWindows: true,
      home: true,
    }),
  );
  expect(
    distinct(inputs.map((i) => (i.type === "side" ? i.action : null))),
  ).toEqual(
    members<Exclude<SideAction, "off">>({
      home: true,
      switcher: true,
      back: true,
      forward: true,
    }),
  );
  expect(
    distinct(inputs.map((i) => (i.type === "key" ? i.alt : null))),
  ).toEqual(members<"left" | "right">({ left: true, right: true }));
  expect(
    distinct(requests.map((r) => (r.type === "edge" ? r.side : null))),
  ).toEqual(members<"left" | "right">({ left: true, right: true }));
  const settings = requests.flatMap((r) => ("settings" in r ? r.settings : []));
  expect(distinct(settings.map((s) => s.mode))).toEqual(
    members<Settings["mode"]>({ touch: true, pointer: true, precise: true }),
  );
  expect(distinct(settings.map((s) => s.orientation))).toEqual(
    members<Settings["orientation"]>({
      portrait: true,
      topLeft: true,
      topRight: true,
      upsideDown: true,
    }),
  );
  expect(distinct(settings.map((s) => s.ratio))).toEqual(
    members<Settings["ratio"]>({
      full: true,
      tall: true,
      wide: true,
      classic: true,
    }),
  );
  expect(distinct(statuses.map((s) => s.agent?.access))).toEqual(
    members<NonNullable<NonNullable<Status["agent"]>["access"]>>({
      view: true,
      control: true,
    }),
  );
});
