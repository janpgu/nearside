// Treat 100 CSS pixels or three lines as one wheel notch. A page request
// gets a short burst. HID wheel reports carry only whole steps.
const STEP_MS = 16;
const MAX_STEPS = 5;
const IDLE_MS = 120;

export class PreciseWheel {
  private timer?: number;
  private lastEvent = -Infinity;
  private down = false;
  private pending = 0;
  private emit?: (down: boolean) => void;

  reset() {
    window.clearTimeout(this.timer);
    this.timer = undefined;
    this.pending = 0;
    this.emit = undefined;
  }

  push(deltaY: number, mode: number, emit: (down: boolean) => void) {
    if (!Number.isFinite(deltaY) || !deltaY) return;
    const now = performance.now();
    const down = deltaY > 0;
    if (down !== this.down || now - this.lastEvent > IDLE_MS) this.reset();
    this.lastEvent = now;
    this.down = down;
    this.emit = emit;
    const steps =
      mode === WheelEvent.DOM_DELTA_LINE
        ? deltaY / 3
        : mode === WheelEvent.DOM_DELTA_PAGE
          ? deltaY * 3
          : deltaY / 100;
    this.pending = Math.min(MAX_STEPS, this.pending + Math.abs(steps));
    if (this.timer === undefined) this.drain();
  }

  private drain = () => {
    this.timer = undefined;
    // Never replay a burst after a stalled WebView. Keep the rounding
    // remainder so a stream of small deltas retains its overall distance.
    if (performance.now() - this.lastEvent > IDLE_MS) return this.reset();
    if (this.pending < 0.5) return;
    this.pending -= 1;
    this.emit?.(this.down);
    this.timer = window.setTimeout(this.drain, STEP_MS);
  };
}
