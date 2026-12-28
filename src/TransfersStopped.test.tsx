// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { Transfers } from "./Transfers";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

it("reports why the listener stopped instead of an expired code", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  HTMLDialogElement.prototype.showModal = function () {
    this.open = true;
  };
  const actions: unknown[] = [];
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    if (command === "transfer_setup")
      return { addresses: ["192.168.1.25"], paired: true };
    if (command === "transfer_status")
      return {
        verified: false,
        view: { state: "stopped", reason: "Windows stopped listening." },
        dropped: null,
        dropError: false,
      };
    actions.push(args);
  });
  const host = document.body.appendChild(document.createElement("div"));
  const root = createRoot(host);
  const button = (text: string) =>
    Array.from(document.querySelectorAll("button")).find((el) =>
      el.textContent?.includes(text),
    )!;
  await act(async () => root.render(<Transfers onClose={() => {}} />));
  await act(async () => button("Receive from device").click());
  expect(host.textContent).toContain("Windows stopped listening.");
  expect(host.textContent).not.toContain("expired");
  await act(async () => button("Back to setup").click());
  expect(actions.at(-1)).toEqual({ action: { type: "close" } });
  await act(async () => root.unmount());
});
