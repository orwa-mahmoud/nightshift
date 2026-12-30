import { type AssistantPlace, BLOCK_EDGES, CHAT_PANEL_SIZE, type ChatPanelPlace, INLINE_EDGES } from "@contracts/settings";
import { LAYOUT } from "@core/constants";
import { type Box, LAUNCHER_SIZE, placeOfBox, type Room } from "./assistant-place";

const { floatEdgePx: EDGE_ROOM, floatGapPx: PANEL_GAP } = LAYOUT;

/** Which way from the middle: before it, at it or after it. */
type Side = -1 | 0 | 1;

/** What a press on a panel takes: an edge or a corner of it, or with zeros the whole panel. */
export interface Hold {
  readonly x: Side;
  readonly y: Side;
}
export const WHOLE: Hold = { x: 0, y: 0 };
/** The panel's edges and corners. */
export const RIMS: readonly Hold[] = [
  { x: 0, y: -1 }, { x: 1, y: -1 }, { x: 1, y: 0 }, { x: 1, y: 1 },
  { x: 0, y: 1 }, { x: -1, y: 1 }, { x: -1, y: 0 }, { x: -1, y: -1 },
];

const clamp = (value: number, min: number, max: number): number => Math.min(Math.max(value, min), Math.max(min, max));

/** The box of a kept place, whole inside the window whatever the window's size has become. */
export const boxOf = (place: ChatPanelPlace, room: Room, dir: "ltr" | "rtl"): Box => {
  const width = Math.min(Math.max(place.width, CHAT_PANEL_SIZE.minWidth), room.width - 2 * EDGE_ROOM);
  const height = Math.min(Math.max(place.height, CHAT_PANEL_SIZE.minHeight), room.height - 2 * EDGE_ROOM);
  const right = (place.inline === INLINE_EDGES.end) === (dir === "ltr");
  const left = right ? room.width - place.inlineOffset - width : place.inlineOffset;
  const top = place.block === BLOCK_EDGES.bottom ? room.height - place.blockOffset - height : place.blockOffset;
  return { left: clamp(left, EDGE_ROOM, room.width - EDGE_ROOM - width), top: clamp(top, EDGE_ROOM, room.height - EDGE_ROOM - height), width, height };
};

/** The place a panel's box is kept as. */
export const panelPlaceOf = (box: Box, room: Room, dir: "ltr" | "rtl"): ChatPanelPlace => ({ ...placeOfBox(box, room, dir), width: Math.round(box.width), height: Math.round(box.height) });

/**
 * The place of a panel never moved: `count` of them stand in a row from the button's side, beside the
 * button's nearer top or bottom, narrower when the window has no room for them at their usual width.
 */
export const rowPlace = (button: AssistantPlace, slot: number, count: number, room: Room): ChatPanelPlace => {
  const width = Math.min(CHAT_PANEL_SIZE.width, Math.floor((room.width - 2 * EDGE_ROOM - (count - 1) * PANEL_GAP) / count));
  const row = count * width + (count - 1) * PANEL_GAP;
  const past = button.blockOffset + LAUNCHER_SIZE + PANEL_GAP;
  return {
    ...button,
    inlineOffset: clamp(button.inlineOffset, EDGE_ROOM, room.width - EDGE_ROOM - row) + slot * (width + PANEL_GAP),
    blockOffset: past,
    width,
    height: Math.min(CHAT_PANEL_SIZE.height, room.height - past - 2 * EDGE_ROOM),
  };
};

/** One side of a box after its start, its end or the whole of it was pulled, never past the window nor below its smallest size. */
const pulled = (start: number, size: number, hold: -1 | 0 | 1, by: number, min: number, room: number): readonly [number, number] => {
  if (hold === 1) return [start, clamp(size + by, min, room - EDGE_ROOM - start)];
  const end = start + size;
  const from = clamp(start + by, EDGE_ROOM, end - min);
  return [from, end - from];
};

/** The box once what was taken of it is pulled so far: moved as a whole, or made larger or smaller by an edge or a corner. */
export const pull = (box: Box, hold: Hold, dx: number, dy: number, room: Room): Box => {
  if (hold.x === 0 && hold.y === 0) {
    return { ...box, left: clamp(box.left + dx, EDGE_ROOM, room.width - EDGE_ROOM - box.width), top: clamp(box.top + dy, EDGE_ROOM, room.height - EDGE_ROOM - box.height) };
  }
  const [left, width] = hold.x === 0 ? [box.left, box.width] : pulled(box.left, box.width, hold.x, dx, CHAT_PANEL_SIZE.minWidth, room.width);
  const [top, height] = hold.y === 0 ? [box.top, box.height] : pulled(box.top, box.height, hold.y, dy, CHAT_PANEL_SIZE.minHeight, room.height);
  return { left, top, width, height };
};
