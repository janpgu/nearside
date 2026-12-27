import { useEffect, useRef, useState } from "react";
import { Volume2, VolumeX } from "lucide-react";
import type { Request } from "./bridge";

export function AudioControls({
  stream,
  send,
}: {
  stream: number;
  send: (command: Request) => void;
}) {
  const [volume, setVolume] = useState(100);
  const lastAudible = useRef(100);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  function set(percent: number, immediate = false) {
    setVolume(percent);
    if (percent > 0) lastAudible.current = percent;
    window.clearTimeout(timer.current);
    const apply = () => send({ type: "volume", stream, percent });
    if (immediate) apply();
    else timer.current = window.setTimeout(apply, 70);
  }
  const action = volume ? "Mute mirror" : "Unmute mirror";
  return (
    <div className="audio">
      <button
        className="icon"
        title={action}
        aria-label={action}
        onClick={() => set(volume ? 0 : lastAudible.current, true)}
      >
        {volume ? <Volume2 /> : <VolumeX />}
      </button>
      <input
        type="range"
        min="0"
        max="100"
        aria-label="Mirror volume"
        aria-valuetext={volume + "%"}
        value={volume}
        onChange={(event) => set(event.target.valueAsNumber)}
      />
      <span>{volume}%</span>
    </div>
  );
}
