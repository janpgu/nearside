import { invoke } from "@tauri-apps/api/core";

// UxPlay supplies Annex B units, with the SPS and PPS before an IDR picture.
export function inspectFrame(bytes: Uint8Array) {
  let codec: string | undefined;
  let key = false;
  for (let i = 0; i + 3 < bytes.length; i++) {
    if (bytes[i] || bytes[i + 1] || bytes[i + 2] !== 1) continue;
    const type = bytes[i + 3] & 31;
    if (type === 7 && i + 6 < bytes.length) {
      codec =
        "avc1." +
        Array.from(bytes.subarray(i + 4, i + 7), (b) =>
          b.toString(16).padStart(2, "0"),
        ).join("");
    }
    if (type === 5 || type === 1) {
      key = type === 5;
      break;
    }
  }
  return { codec, key };
}

export function play(
  stream: number,
  canvas: HTMLCanvasElement,
  picture: (width: number, height: number) => void,
  failure: (message: string) => void,
) {
  let decoder: VideoDecoder | undefined;
  let closed = false;
  let codec: string | undefined;
  let first = true;
  function close() {
    closed = true;
    if (decoder && decoder.state !== "closed") decoder.close();
  }
  function fail(message: string) {
    if (closed) return;
    close();
    failure(message);
  }
  async function pump() {
    const context = canvas.getContext("2d", { alpha: false });
    if (!context || typeof VideoDecoder === "undefined") {
      fail("Video decoding unavailable. Update Microsoft Edge WebView2.");
      return;
    }
    decoder = new VideoDecoder({
      error: () =>
        fail("Cannot decode this AirPlay stream. Reconnect your iPhone."),
      output(frame) {
        try {
          if (closed) return;
          const { displayWidth: w, displayHeight: h } = frame;
          const changed = first || w !== canvas.width || h !== canvas.height;
          if (changed) {
            canvas.width = w;
            canvas.height = h;
          }
          context.drawImage(frame, 0, 0, w, h);
          if (changed) picture(w, h);
          first = false;
        } catch {
          fail("Cannot display video. Reconnect your iPhone.");
        } finally {
          frame.close();
        }
      },
    });
    let started = false;
    while (!closed) {
      const packet = await invoke<ArrayBuffer>("frame", { stream });
      const bytes = new Uint8Array(packet);
      if (closed || !bytes.byteLength) return;
      const info = inspectFrame(bytes);
      if (info.codec && info.codec !== codec) {
        codec = info.codec;
        decoder.configure({ codec, optimizeForLatency: true });
        started = false;
      }
      if (!codec || (!started && !info.key)) continue;
      if (decoder.decodeQueueSize > 12) {
        fail("Video decoding fell behind. Reconnect your iPhone.");
        return;
      }
      decoder.decode(
        new EncodedVideoChunk({
          data: bytes,
          type: info.key ? "key" : "delta",
          timestamp: Math.round(performance.now() * 1000),
        }),
      );
      started = true;
    }
  }
  void pump().catch(() =>
    fail("Video stream interrupted. Reconnect your iPhone."),
  );
  return close;
}
