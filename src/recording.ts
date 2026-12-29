import { defaults, encoding } from "./recordOptions";
import type { FrameStats } from "./video";
import { MirrorAudio, reason } from "./recordAudio";
import { Channel, invoke } from "@tauri-apps/api/core";

// Keep the encoder size constant through changes in AirPlay resolution and
// orientation. The canvas contains no desktop pixels or Nearside controls.
export function fitFrame(
  source: HTMLCanvasElement,
  output: HTMLCanvasElement,
  context: CanvasRenderingContext2D,
) {
  const scale = Math.min(
    output.width / source.width,
    output.height / source.height,
  );
  const w = source.width * scale,
    h = source.height * scale;
  if (w < output.width || h < output.height) {
    context.fillStyle = "black";
    context.fillRect(0, 0, output.width, output.height);
  }
  context.drawImage(
    source,
    (output.width - w) / 2,
    (output.height - h) / 2,
    w,
    h,
  );
}

export type RecordingDone = (
  message: string,
  outcome: "saved" | "failed",
) => void;

export function record(
  source: HTMLCanvasElement,
  stream: number,
  done: RecordingDone,
  saving?: () => void,
  started?: () => void,
  options = defaults,
  stats?: FrameStats | null,
) {
  const target = document.createElement("canvas");
  const context = target.getContext("2d", { alpha: false });
  if (!context || !target.captureStream || typeof MediaRecorder === "undefined")
    throw new Error("Recording requires a newer WebView2 runtime.");
  const settings = encoding(options);
  // H.264 encoders can require even dimensions.
  target.width = source.width + (source.width % 2);
  target.height = source.height + (source.height % 2);
  let sound: MirrorAudio | undefined;
  const media = target.captureStream(30);
  let previous: number | undefined;
  let lastDraw = -Infinity;
  const draw = () => {
    // AirPlay can stop sending on a still screen. Refresh occasionally so
    // MediaRecorder still timestamps the stationary tail of a clip.
    const now = performance.now();
    if (stats && previous === stats.totalFrames && now - lastDraw < 250) return;
    fitFrame(source, target, context);
    previous = stats?.totalFrames;
    lastDraw = now;
  };
  let timer: number | undefined;
  let recorder: MediaRecorder | undefined;
  let stopped = false;
  let released = false;
  let failure = "";
  // A lost chunk leaves a gap. Nothing after it can be appended safely.
  let broken = false;
  let pending = 0;
  let writes = Promise.resolve();
  function release() {
    if (released) return;
    released = true;
    sound?.close();
    window.clearInterval(timer);
    media.getTracks().forEach((track) => track.stop());
  }
  // Keep the first failure. Later ones are usually its consequences.
  function fail(message: string) {
    failure ||= message;
    stop();
  }
  function stop() {
    if (stopped) return;
    stopped = true;
    saving?.();
    if (recorder?.state === "recording") recorder.stop();
    release();
  }
  async function start() {
    let id: string;
    try {
      id = await invoke<string>("start_recording", {
        stream,
        audio: options.audio,
        stop: new Channel<void>(stop),
      });
    } catch (e) {
      release();
      done(reason(e), "failed");
      return;
    }
    async function finish() {
      release();
      try {
        await writes;
      } catch (e) {
        failure ||= reason(e);
      }
      try {
        const file = await invoke<string | null>("finish_recording", {
          id,
          failed: Boolean(failure),
        });
        const path = "Videos → Nearside → " + file;
        if (!file)
          done(
            failure || "Recording stopped before the first frame.",
            "failed",
          );
        else if (failure)
          done(
            failure.replace(/[^.!?]$/, "$&.") +
              " Partial video saved to " +
              path,
            "failed",
          );
        else done("Saved to " + path, "saved");
      } catch (e) {
        done(failure || reason(e), "failed");
      }
    }
    if (stopped) {
      await finish();
      return;
    }
    try {
      if (options.audio) {
        sound = new MirrorAudio();
        await sound.attach(id, media, (message) => {
          if (message) fail(message);
          else stop();
        });
        if (stopped) {
          await finish();
          return;
        }
      }
      recorder = new MediaRecorder(media, settings);
      recorder.ondataavailable = ({ data }) => {
        if (!data.size || broken) return;
        // Serialize writes and cap the queue if storage or IPC stalls.
        if (pending + data.size > 16 * 1024 * 1024) {
          broken = true;
          fail("Recording stopped. Storage could not keep up.");
          return;
        }
        pending += data.size;
        writes = writes
          .then(async () => {
            const bytes = await data.arrayBuffer();
            await invoke("recording_chunk", bytes, {
              headers: { "x-nearside-recording": id },
            });
          })
          .finally(() => {
            pending -= data.size;
          });
        void writes.catch((e) => {
          broken = true;
          fail(reason(e));
        });
      };
      recorder.onerror = () =>
        fail("Recording interrupted by the video encoder.");
      recorder.onstart = () => {
        if (!stopped) started?.();
      };
      recorder.onstop = () => void finish();
      recorder.start(1000);
      if (stopped) return;
      draw();
      timer = window.setInterval(() => {
        try {
          draw();
        } catch {
          fail("Recording interrupted. Cannot draw the mirror.");
        }
      }, 1000 / 30);
    } catch (e) {
      failure ||= reason(e);
      if (recorder?.state === "recording") stop();
      else await finish();
    }
  }
  void start();
  return stop;
}
