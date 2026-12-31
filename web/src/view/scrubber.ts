import type { Player } from "../player";
import type { Diagram } from "./diagram";

/** Turns pointer, wheel and touch on the diagram into seeking and zooming. */
export function attachScrubber(canvas: HTMLCanvasElement, diagram: Diagram, player: Player): void {
  const pointers = new Map<number, number>();
  let onOverview = false;
  let pinch: { distance: number; middle: number } | null = null;

  const place = (event: PointerEvent) => {
    const box = canvas.getBoundingClientRect();
    return { x: event.clientX - box.left, y: event.clientY - box.top };
  };

  const seek = (x: number) => {
    if (onOverview) {
      const t = diagram.overviewTimeAt(x);
      player.seek(t);
      diagram.view.pan(t - (diagram.view.from + diagram.view.to) / 2);
    } else {
      player.seek(diagram.timeAt(x));
    }
  };

  const readPinch = () => {
    const [a, b] = [...pointers.values()];
    return { distance: Math.max(20, Math.abs(a - b)), middle: (a + b) / 2 };
  };

  canvas.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    const { x, y } = place(event);
    canvas.setPointerCapture(event.pointerId);
    pointers.set(event.pointerId, x);
    player.playing = false;
    if (pointers.size === 2) {
      pinch = readPinch();
    } else {
      onOverview = diagram.isOverview(y);
      seek(x);
    }
  });

  canvas.addEventListener("pointermove", (event) => {
    if (!pointers.has(event.pointerId)) return;
    const { x } = place(event);
    pointers.set(event.pointerId, x);
    if (pinch && pointers.size === 2) {
      const next = readPinch();
      const held = diagram.timeAt(pinch.middle);
      diagram.view.zoom(pinch.distance / next.distance, held);
      diagram.view.pan(held - diagram.timeAt(next.middle));
      pinch = next;
    } else if (!pinch) {
      seek(x);
    }
  });

  const release = (event: PointerEvent) => {
    pointers.delete(event.pointerId);
    if (pointers.size === 0) pinch = null;
  };
  canvas.addEventListener("pointerup", release);
  canvas.addEventListener("pointercancel", release);

  canvas.addEventListener(
    "wheel",
    (event) => {
      const pageScrolls = document.documentElement.scrollHeight > window.innerHeight;
      if (pageScrolls && !event.ctrlKey && event.deltaX === 0) return;
      event.preventDefault();
      const sideways = event.shiftKey ? event.deltaY || event.deltaX : event.deltaX;
      if (event.shiftKey || Math.abs(event.deltaX) > Math.abs(event.deltaY)) {
        diagram.view.pan((sideways / canvas.clientWidth) * diagram.view.span);
      } else {
        const x = event.clientX - canvas.getBoundingClientRect().left;
        diagram.view.zoom(Math.exp(event.deltaY * 0.002), diagram.timeAt(x));
      }
    },
    { passive: false },
  );
}
