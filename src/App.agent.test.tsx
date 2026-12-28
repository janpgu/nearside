// @vitest-environment jsdom
import { act } from "react";
import { expect, it, vi } from "vitest";
import {
  button,
  calls,
  clickLabel,
  liveMirror,
  press,
  status,
  tick,
} from "./App.harness";

it("starts MCP only on request and asks before allowing control", async () => {
  await liveMirror();
  clickLabel("Mirror tools");
  await act(async () => button("Start MCP").click());
  expect(calls).toHaveBeenCalledWith("start_agent", { stream: 12 });
  status.agent = { id: 5, code: null, access: null, frame: null };
  await tick();
  expect(
    document.querySelector('dialog[aria-label="MCP access"][open]'),
  ).toBeTruthy();
  expect(button("Allow viewing only")).toBeUndefined();
  status.agent.code = "012345";
  status.token = null;
  await tick();
  expect(button("Allow viewing and control").disabled).toBe(true);
  expect(document.body.textContent).toContain("012345");
  await act(async () => button("Allow viewing only").click());
  expect(calls).toHaveBeenCalledWith("approve_agent", {
    id: 5,
    code: "012345",
    minutes: 10,
    control: false,
  });
  status.agent.access = "view";
  status.agent.code = null;
  await tick();
  await act(async () => button("Stop MCP").click());
  expect(calls).toHaveBeenCalledWith("stop_agent");
});

it("recalls a launcher's duration without granting it access", async () => {
  await liveMirror();
  localStorage.setItem(
    "nearside.mcp.launcher",
    JSON.stringify({ digest: "test", minutes: 60 }),
  );
  status.agent = {
    id: 6,
    code: "123456",
    access: null,
    frame: null,
    launcher: { name: "Test.exe", digest: "test" },
  };
  await tick();
  expect(document.body.textContent).toContain("Test.exe (remembered)");
  expect(
    document.querySelector<HTMLSelectElement>("dialog[open] select")?.value,
  ).toBe("60");
  expect(calls.mock.calls.some(([name]) => name === "approve_agent")).toBe(
    false,
  );
  status.agent.access = "control";
  status.agent.activity = "Typing";
  await tick();
  expect(button("Stop MCP").textContent).toContain("Typing");
  localStorage.removeItem("nearside.mcp.launcher");
});

it("keeps approved MCP control on blur while ignoring manual keystrokes", async () => {
  await liveMirror();
  status.agent = { id: 5, code: null, access: "control", frame: null };
  await tick();
  calls.mockClear();
  act(() => {
    window.dispatchEvent(new Event("blur"));
  });
  press("a", "KeyA");
  expect(calls.mock.calls).toEqual([
    ["request", { request: { type: "blur" } }],
  ]);
  await act(async () => button("Stop MCP · Control").click());
  expect(calls).toHaveBeenLastCalledWith("stop_agent");
});

it("returns one in-memory image per MCP request and rejects stale dimensions", async () => {
  await liveMirror();
  const data = new ArrayBuffer(16);
  const encode = vi
    .spyOn(HTMLCanvasElement.prototype, "toBlob")
    .mockImplementation((cb) =>
      cb({ arrayBuffer: async () => data, size: data.byteLength } as Blob),
    );
  const canvas = document.querySelector("canvas")!;
  status.display = {
    key: "test",
    width: canvas.width,
    height: canvas.height,
    revision: 7,
  };
  status.agent = { id: 5, code: null, access: "control", frame: null };
  await tick();
  expect(encode).not.toHaveBeenCalled();
  status.agent.frame = {
    id: 19,
    width: canvas.width,
    height: canvas.height,
    revision: 7,
  };
  await tick();
  await tick();
  expect(encode).toHaveBeenCalledExactlyOnceWith(
    expect.any(Function),
    "image/jpeg",
    0.93,
  );
  expect(calls).toHaveBeenCalledWith("agent_frame", data, {
    headers: { "x-nearside-frame": "19" },
  });
  status.agent.frame.id = 20;
  status.agent.frame.width++;
  await tick();
  expect(encode).toHaveBeenCalledTimes(1);
  expect(calls).toHaveBeenCalledWith("agent_frame", new ArrayBuffer(0), {
    headers: { "x-nearside-frame": "20" },
  });
  expect(calls.mock.calls.some(([cmd]) => cmd === "screenshot")).toBe(false);
});
