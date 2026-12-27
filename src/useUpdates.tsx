import { useEffect, useState, useCallback, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";

export function useUpdates(enabled: boolean) {
  const [version, setVersion] = useState<string | null>(null);
  const [message, setMessage] = useState("");
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const started = useRef(false);
  const busy = useRef(false);
  const check = useCallback(async () => {
    if (busy.current) return;
    busy.current = true;
    setChecking(true);
    setMessage("");
    try {
      const next = await invoke<string | null>("check_update");
      setVersion(next);
      if (!next) setMessage("Nearside is up to date.");
    } catch (error) {
      setMessage(String(error));
    } finally {
      busy.current = false;
      setChecking(false);
    }
  }, []);
  useEffect(() => {
    if (!enabled) return;
    if (!started.current) {
      started.current = true;
      void check();
    }
    const timer = window.setInterval(() => void check(), 6 * 60 * 60 * 1000);
    return () => window.clearInterval(timer);
  }, [enabled, check]);
  async function install() {
    setMessage("");
    if (busy.current || !version) return;
    busy.current = true;
    setInstalling(true);
    try {
      await invoke("install_update", { version });
    } catch (error) {
      setMessage(String(error));
    } finally {
      busy.current = false;
      setInstalling(false);
    }
  }
  const action = enabled ? (
    <div className="update">
      {version && (
        <button
          disabled={installing || checking}
          onClick={() => void install()}
        >
          {installing
            ? "Verifying update…"
            : "Install " + version + " and restart"}
        </button>
      )}
      <button
        className="quiet"
        disabled={checking || installing}
        onClick={() => void check()}
      >
        {checking ? "Checking…" : "Check for updates"}
      </button>
      {message && <p role="status">{message}</p>}
    </div>
  ) : (
    <p>Automatic updates aren’t configured for this build.</p>
  );
  return { version, action, installing };
}
