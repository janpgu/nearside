import { useEffect, useRef, useState, type RefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Bot, Square } from "lucide-react";
import type { Status } from "./bridge";

export function AgentButton({
  stream,
  onError,
}: {
  stream: number;
  onError: (message: string) => void;
}) {
  return (
    <button
      onClick={(event) => {
        event.currentTarget.closest("dialog")?.close();
        void invoke("start_agent", { stream }).catch((error) =>
          onError(String(error)),
        );
      }}
    >
      <Bot /> Start MCP
    </button>
  );
}

type Access = NonNullable<Status["agent"]>;

export function AgentSession({
  agent,
  canvas,
  armed,
  revision,
  onError,
}: {
  agent: Access;
  canvas: RefObject<HTMLCanvasElement | null>;
  armed: boolean;
  revision: number | undefined;
  onError: (message: string) => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);

  const { id, code, access, frame } = agent;
  const shot = frame?.id;
  const width = frame?.width;
  const height = frame?.height;
  const requested = frame?.revision;
  useEffect(() => {
    if (!access) dialog.current?.showModal();
  }, [access]);
  useEffect(() => {
    if (!access || shot === undefined) return;
    let cancelled = false;
    const source = canvas.current;
    async function respond() {
      const image =
        source &&
        source.width === width &&
        source.height === height &&
        requested === revision
          ? await new Promise<Blob | null>((resolve) =>
              source.toBlob(resolve, "image/jpeg", 0.93),
            )
          : null;
      const bytes =
        image && image.size <= 8 * 1024 * 1024
          ? await image.arrayBuffer()
          : new ArrayBuffer(0);
      if (!cancelled)
        await invoke("agent_frame", bytes, {
          headers: { "x-nearside-frame": String(shot) },
        });
    }
    void respond().catch(() =>
      onError("Couldn’t share this frame with the agent."),
    );
    return () => {
      cancelled = true;
    };
  }, [access, canvas, shot, width, height, requested, revision, onError]);

  function stop() {
    void invoke("stop_agent").catch((error) => onError(String(error)));
  }
  if (access)
    return (
      <button
        className="agent-stop"
        title={`Stop MCP access · ${agent.remaining ?? 0}s remaining`}
        onClick={stop}
      >
        <Square /> Stop MCP ·{" "}
        {agent.activity ?? (access === "view" ? "View" : "Control")}
      </button>
    );

  return (
    <dialog ref={dialog} aria-label="MCP access" onCancel={stop}>
      <div className="help">
        <div className="size-title">
          <strong>
            {code ? "Verify your agent" : "Connect an MCP client"}
          </strong>
          <Bot />
        </div>
        {code ? (
          <Approval key={id} agent={agent} armed={armed} stop={stop} />
        ) : (
          <>
            <p>
              Ask your agent to run <code>get_status</code> within 90 seconds.
              You’ll verify a code before sharing anything.
            </p>
            <p>
              Use the installed Nearside.exe with the <code>--mcp</code>{" "}
              argument as a local stdio server on this PC.
            </p>
            <button onClick={stop}>Cancel</button>
          </>
        )}
      </div>
    </dialog>
  );
}

const durations = [10, 30, 60, 120];
const preference = "nearside.mcp.launcher";
function preferredDuration(digest?: string) {
  try {
    const saved = JSON.parse(localStorage.getItem(preference) ?? "null") as {
      digest?: unknown;
      minutes?: unknown;
    } | null;
    if (
      digest &&
      saved?.digest === digest &&
      typeof saved.minutes === "number" &&
      durations.includes(saved.minutes)
    )
      return saved.minutes;
  } catch {
    /* Preferences are optional. */
  }
  return null;
}

function Approval({
  agent,
  armed,
  stop,
}: {
  agent: Access;
  armed: boolean;
  stop: () => void;
}) {
  const { launcher, id, code } = agent;
  const [known] = useState(() => preferredDuration(launcher?.digest));
  const [remember, setRemember] = useState(known !== null);
  const [minutes, setMinutes] = useState(known ?? 10);
  const [problem, setProblem] = useState("");
  function approve(control: boolean) {
    void invoke("approve_agent", { id, code, control, minutes })
      .then(() => {
        if (!launcher) return;
        if (remember)
          localStorage.setItem(
            preference,
            JSON.stringify({ digest: launcher.digest, minutes }),
          );
        else if (known) localStorage.removeItem(preference);
      })
      .catch((error) => setProblem(String(error)));
  }
  return (
    <>
      {launcher && (
        <p>
          Launcher · {launcher.name}
          {known && " (remembered)"}
        </p>
      )}
      <p>Only approve if your agent shows this same code.</p>
      <strong className="agent-code">{code}</strong>
      <p>
        The agent can request screenshots even when Nearside is in the
        background. Images may reach your AI provider.
      </p>
      <p>
        Control lets the agent tap, swipe and type even while you use other
        apps. Minimizing to the tray ends access. Press Esc in Nearside to stop.
      </p>
      <label>
        Session length{" "}
        <select
          value={minutes}
          onChange={(e) => setMinutes(Number(e.target.value))}
        >
          {durations.map((n) => (
            <option key={n} value={n}>
              {n} minutes
            </option>
          ))}
        </select>
      </label>
      {launcher && (
        <label>
          <input
            type="checkbox"
            checked={remember}
            onChange={(e) => setRemember(e.target.checked)}
          />{" "}
          Remember this launcher’s duration on this PC. Always ask for access.
        </label>
      )}
      {problem && (
        <p role="alert" className="error">
          {problem}
        </p>
      )}
      <button onClick={stop}>Cancel</button>
      <button className="primary" onClick={() => approve(false)}>
        Allow viewing only
      </button>
      <button disabled={!armed} onClick={() => approve(true)}>
        Allow viewing and control
      </button>
      {!armed && (
        <p>Enable phone control before starting MCP to allow input.</p>
      )}
    </>
  );
}
