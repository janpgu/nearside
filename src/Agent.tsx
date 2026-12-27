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
  const [problem, setProblem] = useState("");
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
  function approve(control: boolean) {
    void invoke("approve_agent", { id, code, control }).catch((error) =>
      setProblem(String(error)),
    );
  }
  if (access)
    return (
      <button className="agent-stop" title="Stop MCP access" onClick={stop}>
        <Square /> Stop MCP · {access === "view" ? "View" : "Control"}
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
          <>
            <p>Only approve if your agent shows this same code.</p>
            <strong className="agent-code">{code}</strong>
            <p>
              For 10 minutes, the agent can request screenshots even when
              Nearside is in the background. Images may reach your AI provider.
            </p>
            <p>
              Control lets the agent tap, swipe and type even while you use
              other apps. Minimize Nearside to pause agent input. Press Esc in
              Nearside to stop.
            </p>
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
