import { invoke } from "@tauri-apps/api/core";
import { record } from "../../src/recording";
import type { Status } from "../../src/bridge";

function fail(message: string) {
  void invoke("fail_test", { message });
}

async function testWindow() {
  const status = await invoke<Status>("status");
  if (
    status.attached ||
    status.display !== null ||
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
  let ready = false;
  record(
    canvas,
    1,
    (message) => {
      if (!message.startsWith("Saved to")) fail(message);
    },
    undefined,
    () => {
      ready = true;
    },
  );
  // A slow WebView can take longer than the old fixed 600 ms to acquire
  // the native writer and start encoding. Keep drawing until close.
  for (let i = 0; !ready && i < 200; i++)
    await new Promise((resolve) => setTimeout(resolve, 50));
  if (!ready) {
    clearInterval(draw);
    throw new Error("MediaRecorder never reported start");
  }
  await new Promise((resolve) => setTimeout(resolve, 250));
  await invoke("close_test_window");
}

void testWindow().catch((e) => fail(String(e)));
