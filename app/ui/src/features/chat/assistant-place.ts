import { ASSISTANT_OFFSET_MAX, type AssistantPlace, BLOCK_EDGES, INLINE_EDGES } from "@contracts/settings";
import type { CSSProperties } from "react";

/** The button's size, the room kept between it and the window's edge, and between it and its panel, in pixels. */
export const LAUNCHER_SIZE = 52;
export const EDGE_ROOM = 8;
export const PANEL_GAP = 12;

const clampOffset = (value: number): number => Math.min(ASSISTANT_OFFSET_MAX, Math.max(EDGE_ROOM, Math.round(value)));

/**
 * Where a button dropped with its centre at (x, y) sits: measured from the nearer side and the
 * nearer of top and bottom, in the reading direction, never closer to an edge than the edge room.
 */
export const placeOf = (x: number, y: number, width: number, height: number, dir: "ltr" | "rtl"): AssistantPlace => {
  const half = LAUNCHER_SIZE / 2;
  const fromLeft = x - half;
  const fromRight = width - (x + half);
  const fromTop = y - half;
  const fromBottom = height - (y + half);
  const nearRight = fromRight <= fromLeft;
  const end = dir === "rtl" ? !nearRight : nearRight;
  return {
    inline: end ? INLINE_EDGES.end : INLINE_EDGES.start,
    inlineOffset: clampOffset(nearRight ? fromRight : fromLeft),
    block: fromBottom <= fromTop ? BLOCK_EDGES.bottom : BLOCK_EDGES.top,
    blockOffset: clampOffset(Math.min(fromBottom, fromTop)),
  };
};

/** An offset that never pushes something of the given size past the window's far edge. */
const within = (offset: number, size: string, axis: "vw" | "vh"): string => `min(${String(offset)}px, calc(100${axis} - ${size} - ${String(EDGE_ROOM)}px))`;

/** An offset from the bottom that stays clear of a dock spanning that edge. */
const offFloor = (offset: string): string => `max(var(--assistant-floor), ${offset})`;

/** The button's spot: its offsets from its two edges, kept inside the window when the window shrinks. */
export const launcherStyle = (place: AssistantPlace): CSSProperties => {
  const size = `${String(LAUNCHER_SIZE)}px`;
  return {
    [place.inline === INLINE_EDGES.end ? "insetInlineEnd" : "insetInlineStart"]: within(place.inlineOffset, size, "vw"),
    ...(place.block === BLOCK_EDGES.bottom ? { insetBlockEnd: offFloor(within(place.blockOffset, size, "vh")) } : { insetBlockStart: within(place.blockOffset, size, "vh") }),
  };
};

/**
 * The panel's spot beside the button: lined up with the button's side, and opening away from the
 * button's nearer top or bottom, toward the middle of the window.
 */
export const panelStyle = (place: AssistantPlace, width: string): CSSProperties => {
  const atBottom = place.block === BLOCK_EDGES.bottom;
  const offset = `${String(place.blockOffset)}px`;
  const past = `(${atBottom ? offFloor(offset) : offset} + ${String(LAUNCHER_SIZE + PANEL_GAP)}px)`;
  return {
    width,
    [place.inline === INLINE_EDGES.end ? "insetInlineEnd" : "insetInlineStart"]: within(place.inlineOffset, width, "vw"),
    [atBottom ? "insetBlockEnd" : "insetBlockStart"]: `calc${past}`,
    height: `min(640px, calc(100vh - ${past} - ${String(EDGE_ROOM * 2)}px))`,
  };
};
