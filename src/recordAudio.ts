import { invoke } from "@tauri-apps/api/core";

const RATE = 44100;
// Seconds of delay before playing the first chunk after a gap.
const START = 0.035;
// Scheduled seconds ahead of the audio clock: the most allowed, and what
// remains after trimming a backlog.
const LIMIT = 0.12;
const TARGET = 0.06;
// Give up if the audio clock stops for this long while audio still arrives.
const STALLED = 5;

export function reason(error: unknown) {
  return error && typeof error === "object" && "message" in error
    ? String(error.message)
    : String(error);
}

// Video skips whatever a stall delays, so audio must do the same. The gap stays
// silent because the audio clock keeps running. Trimming the oldest frames
// once the lead passes LIMIT keeps a backlog from becoming a lasting offset.
export class AudioTimeline {
  private next = -1;
  private late = false;
  private dropped = 0;

  // Where to play a chunk, and how many of its oldest frames to skip.
  place(now: number, frames: number) {
    const start = this.next >= now ? this.next : now + START;
    const lead = start + frames / RATE - now;
    // Once late, drop down to TARGET instead of hovering at LIMIT.
    const skip =
      lead > (this.late ? TARGET : LIMIT)
        ? Math.ceil((lead - TARGET) * RATE)
        : 0;
    this.late = skip >= frames;
    if (this.late) {
      this.dropped += frames / RATE;
      if (this.dropped > STALLED) throw new Error("Mirror audio fell behind.");
      return null;
    }
    this.dropped = 0;
    this.next = start + (frames - skip) / RATE;
    return { start, skip };
  }
}

// Interleaved 44.1 kHz stereo PCM from the bundled receiver process only.
// Schedule a small jitter buffer on a private destination, never the speakers.
export class MirrorAudio {
  private context = new AudioContext();
  private destination = this.context.createMediaStreamDestination();
  private timeline = new AudioTimeline();
  private closed = false;

  // Calls ended once, with a message only if the audio failed.
  async attach(
    id: string,
    media: MediaStream,
    ended: (failure?: string) => void,
  ) {
    await this.context.resume();
    const first = await read(id);
    if (this.closed) return;
    if (!first) {
      ended();
      return;
    }
    media.addTrack(this.destination.stream.getAudioTracks()[0]);
    const pump = async () => {
      let raw: ArrayBuffer | null = first;
      while (raw && !this.closed) {
        if (raw.byteLength) this.schedule(new Int16Array(raw));
        raw = await read(id);
      }
      if (!this.closed) ended();
    };
    void pump().catch((e: unknown) => {
      if (!this.closed) ended(reason(e));
    });
  }

  private schedule(pcm: Int16Array) {
    const audio = this.context;
    const place = this.timeline.place(audio.currentTime, pcm.length / 2);
    if (!place) return;
    const kept = pcm.subarray(place.skip * 2);
    const buffer = audio.createBuffer(2, kept.length / 2, RATE);
    for (let i = 0; i < 2; i++) {
      const channel = buffer.getChannelData(i);
      for (let j = 0; j < channel.length; j++)
        channel[j] = kept[2 * j + i] / 32768;
    }
    const source = audio.createBufferSource();
    source.buffer = buffer;
    source.connect(this.destination);
    source.start(place.start);
  }

  close() {
    this.closed = true;
    void this.context.close();
  }
}

// Null once the recording or its mirror ended. An empty chunk is silence.
async function read(id: string) {
  try {
    return await invoke<ArrayBuffer>("audio_chunk", { id });
  } catch (e) {
    if ((e as { code?: string } | null)?.code === "ended") return null;
    throw e;
  }
}
