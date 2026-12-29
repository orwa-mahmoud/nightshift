import { ASSISTANT_OFFSET_MAX, type AssistantPlace, BLOCK_EDGES, INLINE_EDGES } from "@contracts/settings";
import { LAYOUT } from "@core/constants";
import type { CSSProperties } from "react";

/** The button's size, in pixels. */
export const LAUNCHER_SIZE = 52;
const { floatEdgePx: EDGE_ROOM, floatGapPx: PANEL_GAP } = LAYOUT;

const clampOffset = (value: number): number => Math.min(ASSISTANT_OFFSET_MAX, Math.max(EDGE_ROOM, Math.round(value)));

/** The window, or something standing in it, in pixels from its left and top. */
export interface Room {
  readonly width: number;
  readonly height: number;
}
export interface Box extends Room {
  readonly left: number;
  readonly top: number;
}

/**
 * Where a box in the window sits: measured from the nearer side and the nearer of top and bottom,
 * in the reading direction, never closer to an edge than the edge room.
 */
export const placeOfBox = (box: Box, room: Room, dir: "ltr" | "rtl"): AssistantPlace => {
  const fromRight = room.width - (box.left + box.width);
  const fromBottom = room.height - (box.top + box.height);
  const nearRight = fromRight <= box.left;
  const end = dir === "rtl" ? !nearRight : nearRight;
  return {
    inline: end ? INLINE_EDGES.end : INLINE_EDGES.start,
    inlineOffset: clampOffset(nearRight ? fromRight : box.left),
    block: fromBottom <= box.top ? BLOCK_EDGES.bottom : BLOCK_EDGES.top,
    blockOffset: clampOffset(Math.min(fromBottom, box.top)),
  };
};

/** Where a button dropped with its centre at (x, y) sits. */
export const placeOf = (x: number, y: number, width: number, height: number, dir: "ltr" | "rtl"): AssistantPlace =>
  placeOfBox({ left: x - LAUNCHER_SIZE / 2, top: y - LAUNCHER_SIZE / 2, width: LAUNCHER_SIZE, height: LAUNCHER_SIZE }, { width, height }, dir);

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
 * The panel's spot in a window as narrow as a phone's: lined up with the button's side, and opening
 * away from the button's nearer top or bottom, toward the middle of the window.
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
