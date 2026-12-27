import { invoke } from "@tauri-apps/api/core";

export async function screenshot(canvas: HTMLCanvasElement, stream: number) {
  const blob = await new Promise<Blob | null>((resolve) =>
    canvas.toBlob(resolve, "image/png"),
  );
  if (!blob) throw new Error("Cannot encode this frame.");
  const file = await invoke<string>("screenshot", await blob.arrayBuffer(), {
    headers: { "x-nearside-stream": String(stream) },
  });
  try {
    await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
    return { file, copied: true };
  } catch {
    return { file, copied: false };
  }
}
