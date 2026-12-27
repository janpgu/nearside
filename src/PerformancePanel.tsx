import { useEffect, useState } from "react";
import type { FrameStats } from "./video";

export function PerformancePanel({ stats }: { stats: FrameStats }) {
  const [open, setOpen] = useState(false);
  const [sample, setSample] = useState<ReturnType<FrameStats["read"]>>(null);
  useEffect(() => {
    if (!open) return;
    function refresh() {
      setSample(stats.read(performance.now()));
    }
    refresh();
    const timer = window.setInterval(refresh, 1000);
    return () => window.clearInterval(timer);
  }, [stats, open]);
  return (
    <details
      className="performance"
      onToggle={(event) => setOpen(event.currentTarget.open)}
    >
      <summary>Performance</summary>
      {sample ? (
        <>
          <p>
            {sample.fps} fps · {sample.queue} peak frames queued
          </p>
          <p>
            Decode to canvas · {sample.median} ms median · {sample.p95} ms p95
          </p>
        </>
      ) : (
        <p>Waiting for more frames…</p>
      )}
      <p>Recent frames only. Excludes Bluetooth, network and monitor delay.</p>
    </details>
  );
}
