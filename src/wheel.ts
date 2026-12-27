// Treat 100 CSS pixels or three lines as one wheel notch. A page request
// gets a short burst. HID wheel reports carry only whole steps.
const STEP_MS = 16;
const MAX_STEPS = 5;
const IDLE_MS = 120;

function notches(delta: number, mode: number) {
  if (mode === WheelEvent.DOM_DELTA_LINE) return delta / 3;
  if (mode === WheelEvent.DOM_DELTA_PAGE) return delta * 3;
  return delta / 100;
}

// WebView2 emits wheel events for two-finger motion, including inertial
// tails. A horizontal drag must fire at most once per continuous gesture.
export class ScrollGesture {
  private last = -Infinity;
  private x = 0;
  private axis?: "vertical" | "swiped";

  reset() {
    this.x = 0;
    this.axis = undefined;
    this.last = -Infinity;
  }
  classify(x: number, y: number, mode: number) {
    if (!Number.isFinite(x) || !Number.isFinite(y)) return;
    const now = performance.now();
    if (now - this.last > 200) this.reset();
    this.last = now;
    if (this.axis === "swiped") return;
    if (this.axis === "vertical") return y ? "vertical" : undefined;
    if (Math.abs(x) > 2 * Math.abs(y)) {
      if (x * this.x < 0) this.x = 0;
      this.x += notches(x, mode);
      if (Math.abs(this.x) < 1.2) return;
      this.axis = "swiped";
      return this.x > 0 ? "left" : "right";
    }
    if (y) {
      this.axis = "vertical";
      return "vertical";
    }
  }
}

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
    const steps = notches(deltaY, mode);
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
