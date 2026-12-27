import { invoke } from "@tauri-apps/api/core";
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

interface Output {
  id: string;
  name: string;
}

export function OutputPicker({ live = false }: { live?: boolean }) {
  const [open, setOpen] = useState(false);
  const [selected, setSelected] = useState("");
  const [outputs, setOutputs] = useState<Output[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  async function load() {
    setBusy(true);
    setError("");
    try {
      const [id, devices] = await invoke<[string, Output[]]>("audio_outputs");
      setOutputs(devices);
      setSelected(id);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  async function choose(id: string) {
    setBusy(true);
    setError("");
    try {
      await invoke("choose_output", { id });
      setSelected(id);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <details
      className="output-picker"
      onToggle={(event) => {
        setOpen(event.currentTarget.open);
        if (event.currentTarget.open && !busy) void load();
      }}
    >
      <summary>Audio output</summary>
      {open && (
        <select
          aria-label="Audio output"
          disabled={busy}
          value={selected}
          onChange={(event) => void choose(event.target.value)}
        >
          <option value="">Windows default</option>
          {selected && !outputs.some((d) => d.id === selected) && (
            <option disabled value={selected}>
              Device unavailable
            </option>
          )}
          {outputs.map((d) => (
            <option key={d.id} value={d.id}>
              {d.name}
            </option>
          ))}
        </select>
      )}
      {live && <p>Changes apply on the next connection.</p>}
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
    </details>
  );
}
