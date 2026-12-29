import {
  useCallback,
  useEffect,
  useEffectEvent,
  useRef,
  useState,
  type HTMLAttributes,
  type KeyboardEvent,
  type PointerEvent,
} from "react";
import {
  area,
  point,
  type Status,
  type Settings,
  type Input,
  type Request,
} from "./bridge";
import type { Gestures } from "./Preferences";
import { PreciseWheel, ScrollGesture } from "./wheel";

export function useMirrorInput(
  status: Status,
  settings: Settings,
  dispatch: (command: Request) => void,
  gestures: Gestures,
) {
  const [focused, setFocused] = useState(true);
  const stage = useRef<HTMLDivElement>(null);
  const lastMove = useRef(-Infinity);
  const drag = useRef<{ id: number; last: ReturnType<typeof point> } | null>(
    null,
  );
  const pendingMove = useRef<{ timer: number; flush: () => void } | null>(null);
  const lastScroll = useRef(-Infinity);
  const gesture = useRef(new ScrollGesture());
  const preciseWheel = useRef(new PreciseWheel());
  const rightAlt = useRef(false);
  const armed = status.token !== null;
  const paused = armed && (!focused || status.layoutPending);
  const keyboard = status.available[3];
  const precise = settings.mode === "precise";
  const cancelHover = useCallback(() => {
    window.clearTimeout(pendingMove.current?.timer);
    pendingMove.current = null;
  }, []);
  useEffect(() => {
    const wheel = preciseWheel.current;
    const motion = gesture.current;
    return () => {
      drag.current = null;
      cancelHover();
      wheel.reset();
      motion.reset();
    };
  }, [
    cancelHover,
    status.token,
    status.display?.revision,
    status.layoutPending,
    settings.mode,
    gestures,
  ]);

  const send = useCallback(
    (command: Request) => {
      if (
        command.type !== "input" &&
        command.type !== "volume" &&
        command.type !== "edge"
      )
        drag.current = null;
      if (command.type !== "input" || command.input.type !== "wheel") {
        preciseWheel.current.reset();
        if (
          command.type !== "input" ||
          !["swipe", "move"].includes(command.input.type)
        )
          gesture.current.reset();
      }
      if (command.type !== "input" || command.input.type !== "move")
        cancelHover();
      dispatch(command);
    },
    [cancelHover, dispatch],
  );
  function input(input: Input) {
    if (
      status.token === null ||
      status.layoutPending ||
      document.querySelector("dialog[open]")
    )
      return;
    // Activation can deliver pointerdown before React renders the focus event.
    // Windows checks the actual foreground window on every request.
    if (!focused && !["down", "up", "leave"].includes(input.type)) return;
    // Keyboard reports carry no position. Send the last move before typing
    // takes over the Bluetooth worker.
    if (
      input.type === "key" ||
      input.type === "edit" ||
      input.type === "pasteWindows"
    )
      pendingMove.current?.flush();
    if (input.type === "move" && drag.current) drag.current.last = input.point;
    send({
      type: "input",
      revision: status.display?.revision,
      token: status.token,
      input,
    });
    return true;
  }

  const measure = useEffectEvent(() => {
    const el = stage.current;
    if (el?.parentElement && document.visibilityState === "visible")
      send({
        type: "layout",
        revision: status.display?.revision,
        area: area(el),
        viewport: area(el.parentElement),
      });
  });

  // Re-measure after the live controls mount and retry on subsequent status
  // polls if Windows was still resizing when it received the last bounds.
  useEffect(() => {
    if (status.layoutPending) measure();
  }, [status]);

  useEffect(() => {
    if (!status.attached) return;
    let timer: number;
    const schedule = () => {
      cancelHover();
      preciseWheel.current.reset();
      window.clearTimeout(timer);
      timer = window.setTimeout(measure, 60);
    };
    const observer = new ResizeObserver(schedule);
    observer.observe(stage.current!);
    window.addEventListener("resize", schedule);
    document.addEventListener("visibilitychange", schedule);
    return () => {
      observer.disconnect();
      window.clearTimeout(timer);
      window.removeEventListener("resize", schedule);
      document.removeEventListener("visibilitychange", schedule);
    };
  }, [status.attached, cancelHover]);

  useEffect(() => {
    const disable = () => send({ type: "disable" });
    const pause = () => {
      rightAlt.current = false;
      setFocused(false);
      send({ type: "blur" });
    };
    const resume = () => setFocused(true);
    window.addEventListener("blur", pause);
    window.addEventListener("focus", resume);
    window.addEventListener("pagehide", disable);
    return () => {
      window.removeEventListener("blur", pause);
      window.removeEventListener("focus", resume);
      window.removeEventListener("pagehide", disable);
    };
  }, [send]);

  useEffect(() => {
    rightAlt.current = false;
    if (status.token === null && status.stream === null) return;
    if (status.token !== null) stage.current?.focus({ preventScroll: true });
    const escape = (event: globalThis.KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        document.querySelector<HTMLDialogElement>("dialog[open]")?.close();
        send({ type: "disable" });
      }
    };
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, [send, status.token, status.stream]);

  const canReverse = armed && settings.mode !== "pointer";
  function reverse() {
    if (canReverse && !paused && !document.querySelector("dialog[open]"))
      send({ type: "reverse", ticket: status.ticket });
  }
  function key(event: KeyboardEvent) {
    if (!armed || paused || event.metaKey || event.nativeEvent.isComposing)
      return;

    // Windows can expose AltGr as Ctrl+Alt. Only use that fallback when we
    // actually saw right Alt go down in this mirror.
    if (event.code === "AltRight") {
      rightAlt.current = true;
      return;
    }
    const altGr =
      event.getModifierState("AltGraph") || (event.altKey && rightAlt.current);
    if (event.ctrlKey && !altGr) {
      if (event.altKey) return;
      if (keyboard && gestures.windowsPaste && event.code === "KeyV") {
        event.preventDefault();
        if (!event.repeat && !drag.current)
          input(
            event.shiftKey
              ? { type: "edit", paste: true }
              : {
                  type: "pasteWindows",
                  layout: gestures.pasteLayout || undefined,
                },
          );
        return;
      }
      if (event.shiftKey) return;
      if (canReverse && event.code === "KeyR") {
        event.preventDefault();
        if (!event.repeat) reverse();
      } else if (keyboard && (event.code === "KeyC" || event.code === "KeyV")) {
        event.preventDefault();
        if (!event.repeat)
          input({ type: "edit", paste: event.code === "KeyV" });
      }
      return;
    }
    if (!keyboard) return;
    const alt = altGr ? "right" : event.altKey ? "left" : undefined;
    const editing =
      event.code === "Enter" ||
      event.code === "Backspace" ||
      event.code.startsWith("Arrow");
    const typing = event.key.length === 1 || event.key === "Dead";
    if (!typing && (alt || !editing)) return;
    event.preventDefault();
    input({ type: "key", code: event.code, shift: event.shiftKey, alt });
  }

  function down(event: PointerEvent<HTMLDivElement>) {
    if (!armed || !event.isPrimary) return;
    if (
      event.pointerType === "mouse" &&
      (event.button === 3 || event.button === 4)
    ) {
      const action = event.button === 3 ? gestures.back : gestures.forward;
      if (action === "off") return;
      event.preventDefault();
      if (paused || event.buttons & 7) return;
      if (action === "home" || action === "switcher") {
        if (!status.available[2]) return;
      } else if (settings.mode === "pointer") return;
      input({ type: "side", action, point: point(event) });
      return;
    }
    if (event.button !== 0 || drag.current) return;
    event.currentTarget.focus();
    event.currentTarget.setPointerCapture(event.pointerId);
    const position = point(event);
    if (input({ type: "down", point: position }))
      drag.current = { id: event.pointerId, last: position };
  }
  function move(event: PointerEvent<HTMLDivElement>) {
    if (
      !armed ||
      !event.isPrimary ||
      (drag.current && drag.current.id !== event.pointerId) ||
      (settings.mode === "touch" && !(event.buttons & 1))
    )
      return;
    const elapsed = event.timeStamp - lastMove.current;
    const position = point(event);
    if (precise) {
      preciseWheel.current.reset();
      // Send the final hover even when the mouse stops between BLE updates.
      cancelHover();
      if (paused) return;
      if (elapsed < 30) {
        const timestamp = event.timeStamp;
        const flush = () => {
          cancelHover();
          lastMove.current = timestamp;
          input({ type: "move", point: position });
        };
        pendingMove.current = {
          timer: window.setTimeout(flush, 30 - elapsed),
          flush,
        };
        return;
      }
    } else if (elapsed < 16) return;
    lastMove.current = event.timeStamp;
    input({ type: "move", point: position });
  }

  function leave(event: PointerEvent<HTMLDivElement>) {
    if (drag.current && drag.current.id !== event.pointerId) return;
    drag.current = null;
    input({ type: "leave" });
  }

  function focusMirror() {
    if (armed) stage.current?.focus({ preventScroll: true });
  }

  // Chromium may navigate on release, before auxclick reaches the stage.
  function preventHistory(event: { button: number; preventDefault(): void }) {
    if (event.button === 3 || event.button === 4) event.preventDefault();
  }
  const bindings: HTMLAttributes<HTMLDivElement> = {
    onKeyDown: key,
    onKeyUp(event) {
      if (event.code === "AltRight") rightAlt.current = false;
    },
    onBlur() {
      rightAlt.current = false;
    },
    onPointerDown: down,
    onAuxClick: preventHistory,
    onMouseUp: preventHistory,
    onPointerMove: move,
    onPointerUp(e) {
      preventHistory(e);
      if (!e.isPrimary || e.button !== 0 || drag.current?.id !== e.pointerId)
        return;
      const { last } = drag.current;
      drag.current = null;
      // The release can arrive between throttled moves, or without a move at all.
      const position = point(e);
      if (last.x !== position.x || last.y !== position.y)
        input({ type: "move", point: position });
      input({ type: "up" });
    },
    onPointerCancel: leave,
    onLostPointerCapture(e) {
      if (drag.current) leave(e);
    },
    onPointerLeave: leave,
    onWheel(e) {
      if (
        !armed ||
        paused ||
        e.ctrlKey ||
        e.buttons ||
        document.querySelector("dialog[open]")
      )
        return;
      const direction = gesture.current.classify(
        e.deltaX,
        e.deltaY,
        e.deltaMode,
      );
      if (!direction) return;
      const position = point(e);
      if (direction !== "vertical") {
        if (gestures.swipe && settings.mode !== "pointer")
          input({
            type: "swipe",
            point: position,
            right: direction === "right",
          });
        return;
      }
      const delta = gestures.reverse ? -e.deltaY : e.deltaY;
      if (settings.mode !== "touch") {
        cancelHover();
        preciseWheel.current.push(delta * gestures.speed, e.deltaMode, (down) =>
          input({ type: "wheel", point: position, down }),
        );
        return;
      }
      if (e.timeStamp - lastScroll.current < 170) return;
      lastScroll.current = e.timeStamp;
      input({ type: "wheel", point: position, down: delta > 0 });
    },
  };
  return { stage, armed, paused, precise, bindings, send, input, focusMirror };
}
