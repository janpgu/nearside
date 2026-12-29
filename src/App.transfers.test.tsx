// @vitest-environment jsdom
import { act } from "react";
import { expect, it, vi } from "vitest";
import { button, calls, clickLabel, render, status } from "./App.harness";

function mockTransfers(
  addresses = ["192.168.1.25"],
  paired = false,
  shared: string | null = null,
) {
  let snapshot: unknown = null;
  const actions: unknown[] = [];
  calls.mockImplementation(async (command, args) => {
    switch (command) {
      case "status":
        return structuredClone(status);
      case "transfer_setup":
        return {
          addresses,
          paired,
          shared,
          listening: !!shared && addresses.includes(shared),
        };
      case "transfer_action":
        actions.push(args);
        return;
      case "transfer_status":
        return snapshot;
    }
  });
  return {
    actions,
    update(value: unknown) {
      snapshot = value;
    },
  };
}

it("pairs separately from mirroring and stops the listener on close", async () => {
  const panel = mockTransfers();
  await render();
  expect(calls.mock.calls.some(([cmd]) => cmd.startsWith("transfer_"))).toBe(
    false,
  );
  await act(async () => clickLabel("Transfers"));
  expect(panel.actions).toEqual([]);
  panel.update({
    view: { state: "pair", qr: "data:image/svg+xml;base64,QQ==" },
  });
  await act(async () => button("Start transfers").click());
  expect(panel.actions).toEqual([
    { action: { type: "open", address: "192.168.1.25" } },
  ]);
  expect(document.querySelector(".pair-qr")).toBeTruthy();
  panel.update({ view: { state: "confirm", code: "012345", id: 12 } });
  await act(async () => {
    await vi.advanceTimersByTimeAsync(500);
  });
  expect(document.querySelector(".transfer-code")?.textContent).toBe("012345");
  panel.update({ view: { state: "ready", message: "Phone paired." } });
  await act(async () => button("Codes match").click());
  expect(panel.actions.at(-1)).toEqual({
    action: { type: "answer", id: 12, allow: true },
  });
  expect(button("Send clipboard")).toBeTruthy();
  await act(async () => clickLabel("Close transfers"));
  expect(panel.actions.at(-1)).toEqual({ action: { type: "close" } });
  expect(document.querySelector("dialog.transfers")).toBeNull();
  expect(status.stream).toBeNull();
});

it("requires a decision for an incoming clipboard and a dropped file", async () => {
  const panel = mockTransfers();
  await render();
  await act(async () => clickLabel("Transfers"));
  panel.update({
    view: {
      state: "incoming",
      id: 48,
      item: { kind: "png", size: 4096, name: null },
    },
  });
  await act(async () => button("Start transfers").click());
  expect(document.body.textContent).toContain(
    "replaces your Windows clipboard",
  );
  expect(panel.actions).toHaveLength(1);
  panel.update({ view: { state: "ready" }, dropped: "example.mov" });
  await act(async () => button("Decline").click());
  expect(panel.actions.at(-1)).toEqual({
    action: { type: "answer", id: 48, allow: false },
  });
  expect(document.body.textContent).toContain("example.mov");
  panel.update({
    view: {
      state: "offering",
      item: { kind: "file", size: 4096, name: "example.mov" },
    },
  });
  await act(async () => button("Send file").click());
  expect(panel.actions.at(-1)).toEqual({ action: { type: "sendDrop" } });
  expect(document.body.textContent).toContain("Receive from PC");
  panel.update(null);
  await act(async () => {
    await vi.advanceTimersByTimeAsync(500);
  });
  expect(document.body.textContent).toContain("Transfers stopped");
  expect(button("Start transfers")).toBeTruthy();
});

it("shows file preparation and restores the controls if staging fails", async () => {
  const panel = mockTransfers(undefined, true);
  await render();
  await act(async () => clickLabel("Transfers"));
  panel.update({ view: { state: "ready" } });
  await act(async () => button("Receive from device").click());
  let fail!: (reason: string) => void;
  calls.mockReturnValueOnce(new Promise((_, reject) => (fail = reject)));
  await act(async () => button("Choose a file").click());
  expect(document.body.textContent).toContain("Preparing file…");
  await act(async () => fail("Check free space."));
  expect(document.body.textContent).not.toContain("Preparing file…");
  expect(document.body.textContent).toContain("Check free space.");
  expect(button("Choose a file").closest("fieldset")?.disabled).toBe(false);
});

it("tracks the accepted file through progress and returns to a connected transfer panel", async () => {
  const panel = mockTransfers(undefined, true);
  await render();
  await act(async () => clickLabel("Transfers"));
  panel.update({
    view: {
      state: "incoming",
      id: 64,
      item: { kind: "file", name: "sample.mov", size: 4000 },
    },
  });
  await act(async () => button("Receive from device").click());
  expect(document.body.textContent).toContain("sample.mov");
  expect(panel.actions).toHaveLength(1);
  panel.update({
    view: {
      state: "progress",
      id: 64,
      sent: 1000,
      total: 4000,
      receiving: true,
    },
  });
  await act(async () => button("Save file").click());
  expect(panel.actions.at(-1)).toEqual({
    action: { type: "answer", id: 64, allow: true },
  });
  expect(document.querySelector("progress")?.position).toBe(0.25);
  panel.update({
    view: { state: "ready", connected: true, message: "Saved sample.mov" },
  });
  await act(async () => {
    await vi.advanceTimersByTimeAsync(300);
  });
  expect(document.querySelector("progress")).toBeNull();
  expect(document.body.textContent).toContain("Saved sample.mov");
  expect(button("Send clipboard").disabled).toBe(false);
  expect(panel.actions).toHaveLength(2);
});

it("cancels the specific active file without closing the transfers panel", async () => {
  const panel = mockTransfers();
  await render();
  await act(async () => clickLabel("Transfers"));
  panel.update({
    view: {
      state: "progress",
      id: 89,
      sent: 70000,
      total: 140000,
      receiving: true,
    },
  });
  await act(async () => button("Start transfers").click());
  expect(document.querySelector("progress")?.position).toBe(0.5);
  expect(document.body.textContent).toContain("Receiving file · 50%");
  panel.update({ view: { state: "ready", message: "Transfer cancelled." } });
  await act(async () => button("Cancel transfer").click());
  expect(panel.actions.at(-1)).toEqual({
    action: { type: "cancelFile", id: 89 },
  });
  expect(button("Send clipboard")).toBeTruthy();
});

it("remembers only a verified address and starts a paired send in one click", async () => {
  const key = "nearside.transfers.address";
  const home = "192.168.1.160";
  const panel = mockTransfers(["172.23.48.1", home], true);
  await render();
  await act(async () => clickLabel("Transfers"));
  const address = () =>
    document.querySelector<HTMLSelectElement>(".transfers select")!;
  expect(panel.actions).toEqual([]);
  act(() => {
    address().value = home;
    address().dispatchEvent(new Event("change", { bubbles: true }));
  });
  panel.update({ view: { state: "ready", connected: false }, verified: false });
  await act(async () => button("Send clipboard").click());
  expect(panel.actions).toEqual([
    { action: { type: "open", address: home } },
    { action: { type: "clipboard" } },
  ]);
  expect(localStorage.getItem(key)).toBeNull();
  panel.update({
    view: {
      state: "offering",
      connected: true,
      seconds: 61,
      item: { kind: "text", size: 6 },
    },
    verified: true,
  });
  await act(async () => {
    await vi.advanceTimersByTimeAsync(300);
  });
  expect(document.body.textContent).toContain("Tap Copy to clipboard");
  expect(document.body.textContent).toContain("Expires in 61s");
  expect(localStorage.getItem(key)).toBe(home);
  await act(async () => clickLabel("Close transfers"));
  await act(async () => clickLabel("Transfers"));
  expect(address().value).toBe(home);
  panel.update(null);
  await act(async () => button("Forget phone").click());
  await act(async () => button("Remove pairing").click());
  expect(localStorage.getItem(key)).toBeNull();
  expect(button("Start transfers")).toBeTruthy();
});

it("falls back to the current network and never reads the clipboard if quick start needs pairing", async () => {
  const key = "nearside.transfers.address";
  localStorage.setItem(key, "192.168.1.160");
  const panel = mockTransfers(["10.0.0.5", "172.23.48.1"], true);
  await render();
  await act(async () => clickLabel("Transfers"));
  panel.update({
    view: { state: "pair", qr: "data:image/svg+xml;base64,QQ==", seconds: 85 },
  });
  await act(async () => button("Send clipboard").click());
  expect(panel.actions).toEqual([
    { action: { type: "open", address: "10.0.0.5" } },
  ]);
  expect(document.body.textContent).toContain("Code expires in 85s");
  expect(localStorage.getItem(key)).toBe("192.168.1.160");
  localStorage.removeItem(key);
});

it("enables shared clipboard separately and closes only the manual panel", async () => {
  const panel = mockTransfers(["192.168.1.25"], true);
  await render();
  await act(async () => clickLabel("Transfers"));
  expect(panel.actions).toEqual([]);
  expect(document.body.textContent).toContain("including passwords");
  await act(async () => button("Enable shared clipboard").click());
  expect(document.body.textContent).toContain("Shared clipboard · On");
  await act(async () => clickLabel("Close transfers"));
  expect(panel.actions).toEqual([
    { action: { type: "shared", address: "192.168.1.25" } },
    { action: { type: "close" } },
  ]);
});

it("allows revoking shared clipboard when the network is unavailable", async () => {
  const panel = mockTransfers([], true, "192.168.1.25");
  await render();
  await act(async () => clickLabel("Transfers"));
  expect(document.body.textContent).toContain("Shared clipboard · Paused");
  await act(async () => button("Turn off shared clipboard").click());
  expect(panel.actions).toEqual([
    { action: { type: "shared", address: null } },
  ]);
  expect(document.body.textContent).toContain("Shared clipboard · Off");
});
