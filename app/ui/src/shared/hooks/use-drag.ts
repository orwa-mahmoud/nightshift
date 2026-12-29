import { LAYOUT } from "@core/constants";
import { type PointerEvent, useEffect, useRef, useState } from "react";

/** A drag on its way: what was taken, where the pointer is, and how far it came. */
export interface Drag<Taken> {
  readonly taken: Taken;
  readonly x: number;
  readonly y: number;
  readonly dx: number;
  readonly dy: number;
}

interface Press<Taken> {
  readonly taken: Taken;
  readonly x: number;
  readonly y: number;
}

/** The pointer handlers an element that can be dragged takes. */
export interface DragHandlers<E extends HTMLElement> {
  readonly onPointerDown: (event: PointerEvent<E>) => void;
  readonly onPointerMove: (event: PointerEvent<E>) => void;
  readonly onPointerUp: (event: PointerEvent<E>) => void;
  readonly onPointerCancel: () => void;
}

/**
 * Dragging an element: a press becomes a drag once it moves far enough, and its release drops it.
 * Escape drops a drag where it started. `take` answers what a press takes, or null for one that takes
 * nothing. `endsDrag` says, once, whether the click that arrives is only the end of a drag.
 */
export const useDrag = <E extends HTMLElement, Taken>(take: (event: PointerEvent<E>) => Taken | null, onDrop: (drag: Drag<Taken>) => void) => {
  const press = useRef<Press<Taken> | null>(null);
  const dragged = useRef(false);
  /** The drag as it stands right now; a release can arrive before the last move's render. */
  const live = useRef<Drag<Taken> | null>(null);
  const [drag, setDrag] = useState<Drag<Taken> | null>(null);
  const track = (next: Drag<Taken> | null): void => {
    live.current = next;
    setDrag(next);
  };
  const dragging = drag !== null;

  useEffect(() => {
    if (!dragging) return undefined;
    const onKey = (event: KeyboardEvent): void => {
      if (event.key !== "Escape") return;
      dragged.current = true;
      press.current = null;
      track(null);
    };
    window.addEventListener("keydown", onKey);
    return () => { window.removeEventListener("keydown", onKey); };
  }, [dragging]);

  /** The drag the press has become; null while the pointer has not moved far enough. */
  const dragOf = (event: PointerEvent<E>): Drag<Taken> | null => {
    const start = press.current;
    if (start === null) return null;
    const [dx, dy] = [event.clientX - start.x, event.clientY - start.y];
    if (live.current === null && Math.hypot(dx, dy) < LAYOUT.dragStartPx) return null;
    return { taken: start.taken, x: event.clientX, y: event.clientY, dx, dy };
  };

  const handlers: DragHandlers<E> = {
    onPointerDown: (event) => {
      dragged.current = false;
      const taken = take(event);
      if (taken === null) return;
      event.currentTarget.setPointerCapture(event.pointerId);
      press.current = { taken, x: event.clientX, y: event.clientY };
    },
    onPointerMove: (event) => {
      const next = dragOf(event);
      if (next !== null) track(next);
    },
    onPointerUp: (event) => {
      const last = dragOf(event);
      press.current = null;
      if (last === null) return;
      dragged.current = true;
      track(null);
      onDrop(last);
    },
    onPointerCancel: () => {
      press.current = null;
      track(null);
    },
  };
  const endsDrag = (): boolean => {
    const was = dragged.current;
    dragged.current = false;
    return was;
  };
  return { drag, handlers, endsDrag };
};
