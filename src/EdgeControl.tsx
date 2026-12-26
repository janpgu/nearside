import { useEffect, useState } from "react";
import { request } from "./bridge";

type Side = "off" | "left" | "right";

export function EdgeControl({
  token,
  revision,
  paused,
  onError,
}: {
  token: number;
  revision: number;
  paused: boolean;
  onError: (message: string) => void;
}) {
  const [side, setSide] = useState<Side>("off");
  useEffect(() => {
    if (side === "off" || paused) return;
    let busy = false;
    const timer = window.setInterval(() => {
      if (
        busy ||
        document.visibilityState !== "visible" ||
        document.querySelector("dialog[open]")
      )
        return;
      busy = true;
      void request({ type: "edge", token, revision, side })
        .catch((e) => {
          setSide("off");
          onError(String(e));
        })
        .finally(() => {
          busy = false;
        });
    }, 80);
    return () => window.clearInterval(timer);
  }, [token, revision, paused, side, onError]);
  return (
    <div className="edge-control">
      <strong>
        Pointer entry <small>Experimental</small>
      </strong>
      <div role="group" aria-label="Monitor edge">
        {(["off", "left", "right"] as const).map((value) => (
          <button
            key={value}
            aria-pressed={side === value}
            onClick={() => setSide(value)}
          >
            {value[0].toUpperCase() + value.slice(1)}
          </button>
        ))}
      </div>
      {side !== "off" && (
        <p>
          Keep Nearside focused. Rest the pointer on the {side} edge of this
          monitor to enter the phone. Move out normally.
        </p>
      )}
    </div>
  );
}
