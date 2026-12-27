import { invoke } from "@tauri-apps/api/core";
import { record } from "../../src/recording";
import type { Status } from "../../src/bridge";

function fail(message: string) {
  void invoke("fail_test", { message });
}

async function testWindow() {
  const status = await invoke<Status>("status");
  if (
    !status.bundled ||
    status.bluetooth ||
    status.token !== null ||
    status.stream !== null
  )
    throw new Error("Expected an idle bundled mirror");
  for (let i = 0; i < 100 && !document.querySelector("button.connect"); i++)
    await new Promise((resolve) => setTimeout(resolve, 50));
  if (!document.querySelector("button.connect"))
    throw new Error("The React welcome screen did not load");

  const canvas = document.createElement("canvas");
  const ctx = canvas.getContext("2d")!;
  let frame = 0;
  const draw = setInterval(() => {
    ctx.fillStyle = frame++ % 2 ? "blue" : "green";
    ctx.fillRect(0, 0, canvas.width, canvas.height);
  }, 30);
  record(canvas, 1, (message) => {
    if (!message.startsWith("Saved to")) fail(message);
  });
  // Request a native close before the recorder's first periodic chunk.
  await new Promise((resolve) => setTimeout(resolve, 600));
  clearInterval(draw);
  await invoke("close_test_window");
}

void testWindow().catch((e) => fail(String(e)));
