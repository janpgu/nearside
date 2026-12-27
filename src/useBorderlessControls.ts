import { useEffect, useState } from "react";

type Edge = "top" | "bottom";

// Observe the mirror itself so the first press at either edge still goes to iOS.
export function useBorderlessControls(compact: boolean, agentBar: boolean) {
  const [visible, setVisible] = useState<Edge>();
  useEffect(() => {
    if (!compact) return;
    let pending: Edge | undefined;
    let timer: number | undefined;
    let shown: Edge | undefined;
    function hide() {
      window.clearTimeout(timer);
      pending = undefined;
      if (shown) {
        shown = undefined;
        setVisible(undefined);
      }
    }
    function move(event: PointerEvent) {
      if (event.buttons || event.pointerType === "touch") return;
      const top = event.clientY;
      const bottom = window.innerHeight - top;
      // Leave space to travel from the edge to the floating buttons.
      if (
        (shown === "top" && top <= 54) ||
        (shown === "bottom" && bottom <= 54)
      )
        return;
      const edge =
        !agentBar && top <= 12 ? "top" : bottom <= 12 ? "bottom" : undefined;
      if (!shown && pending === edge) return;
      hide();
      if (!edge || document.querySelector("dialog[open]")) return;
      pending = edge;
      timer = window.setTimeout(() => {
        shown = edge;
        setVisible(edge);
      }, 200);
    }
    function press(event: PointerEvent) {
      if (
        event.target instanceof Element &&
        event.target.closest("header, footer")
      )
        return;
      hide();
    }
    document.addEventListener("pointermove", move);
    document.addEventListener("pointerdown", press);
    document.addEventListener("pointerleave", hide);
    window.addEventListener("blur", hide);
    window.addEventListener("resize", hide);
    return () => {
      document.removeEventListener("pointermove", move);
      document.removeEventListener("pointerdown", press);
      document.removeEventListener("pointerleave", hide);
      window.removeEventListener("blur", hide);
      window.removeEventListener("resize", hide);
      hide();
    };
  }, [compact, agentBar]);
  return visible;
}
