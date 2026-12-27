import { invoke } from "@tauri-apps/api/core";

// Interleaved 44.1 kHz stereo PCM from the bundled receiver process only.
// Schedule a small jitter buffer on a private destination, never the speakers.
export class MirrorAudio {
  private context = new AudioContext();
  private destination = this.context.createMediaStreamDestination();
  private next = 0;
  private closed = false;

  async attach(
    id: string,
    media: MediaStream,
    failed: (message: string) => void,
  ) {
    await this.context.resume();
    const read = () => invoke<ArrayBuffer>("audio_chunk", { id });
    const first = await read();
    if (this.closed) return;
    media.addTrack(this.destination.stream.getAudioTracks()[0]);
    const pump = async () => {
      let raw = first;
      while (!this.closed) {
        if (raw.byteLength) this.schedule(new Int16Array(raw));
        raw = await read();
      }
    };
    void pump().catch((e: unknown) => {
      if (!this.closed) failed(String(e));
    });
  }

  private schedule(pcm: Int16Array) {
    const audio = this.context;
    const buffer = audio.createBuffer(2, pcm.length / 2, 44100);
    for (let i = 0; i < 2; i++) {
      const channel = buffer.getChannelData(i);
      for (let j = 0; j < channel.length; j++)
        channel[j] = pcm[2 * j + i] / 32768;
    }
    const source = audio.createBufferSource();
    source.buffer = buffer;
    source.connect(this.destination);
    if (this.next < audio.currentTime || !this.next)
      this.next = audio.currentTime + 0.035;
    if (this.next - audio.currentTime > 0.25)
      throw new Error("Mirror audio fell behind.");
    source.start(this.next);
    this.next += buffer.duration;
  }

  close() {
    this.closed = true;
    void this.context.close();
  }
}
