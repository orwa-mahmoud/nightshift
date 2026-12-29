import { DEFAULT_ASSISTANT_PLACE } from "@contracts/settings";
import { describe, expect, it } from "vitest";
import type { Box, Room } from "./assistant-place";
import { boxOf, panelPlaceOf, pull, rowPlace, WHOLE } from "./panel-place";

const ROOM: Room = { width: 1280, height: 900 };
const BOX: Box = { left: 400, top: 100, width: 420, height: 640 };

const isInside = (box: Box, room: Room): boolean => box.left >= 0 && box.top >= 0 && box.left + box.width <= room.width && box.top + box.height <= room.height;

describe("where a chat panel stands", () => {
  it("is where it was left, in both reading directions", () => {
    for (const dir of ["ltr", "rtl"] as const) expect(boxOf(panelPlaceOf(BOX, ROOM, dir), ROOM, dir)).toEqual(BOX);
  });

  it("keeps to the corner it was put in, whole, when the window becomes smaller", () => {
    const corner = pull(BOX, WHOLE, 5000, 5000, ROOM);
    const small: Room = { width: 700, height: 420 };
    const box = boxOf(panelPlaceOf(corner, ROOM, "ltr"), small, "ltr");
    expect(isInside(box, small)).toBe(true);
    expect(box.left + box.width).toBe(small.width - (ROOM.width - corner.left - corner.width));
  });

  it("never leaves the window, however far it is pulled", () => {
    for (const x of [-1, 0, 1] as const)
      for (const y of [-1, 0, 1] as const)
        for (const by of [-5000, 5000]) expect(isInside(pull(BOX, { x, y }, by, by, ROOM), ROOM)).toBe(true);
  });

  it("changes its size from an edge while the opposite one stays", () => {
    expect(pull(BOX, { x: -1, y: 0 }, -100, 40, ROOM)).toEqual({ ...BOX, left: 300, width: 520 });
    expect(pull(BOX, { x: 1, y: 1 }, 50, 60, ROOM)).toEqual({ ...BOX, width: 470, height: 700 });
    const least = pull(BOX, { x: -1, y: -1 }, 5000, 5000, ROOM);
    expect([least.left + least.width, least.top + least.height]).toEqual([820, 740]);
    expect(least.width).toBeGreaterThan(0);
  });

  it("puts three that were never moved in a row that does not overlap", () => {
    const boxes = [0, 1, 2].map((slot) => boxOf(rowPlace(DEFAULT_ASSISTANT_PLACE, slot, 3, ROOM), ROOM, "ltr"));
    for (const box of boxes) expect(isInside(box, ROOM)).toBe(true);
    const [first, second, third] = boxes as [Box, Box, Box];
    expect(second.left + second.width).toBeLessThan(first.left);
    expect(third.left + third.width).toBeLessThan(second.left);
  });
});
