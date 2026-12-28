import type { LeftWorktree, StorageTree } from "@contracts/health";
import { describe, expect, it } from "vitest";
import { freeableIn, roomByShift } from "./shift-room";

const tree = (path: string, over: Partial<StorageTree> = {}): StorageTree => ({ path, bytes: 100, build: 60, shift: "Night", shiftId: "night", standing: "finished", ...over });
const left = (path: string, over: Partial<LeftWorktree> = {}): LeftWorktree => ({ path, branch: "b", shift: "Night", shiftId: "night", archived: false, bytes: 100, stays: null, files: [], loss: null, ...over });

describe("the room shifts take", () => {
  it("counts a folder that goes whole once, and only the build output of one that stays", () => {
    const rooms = roomByShift([tree("/a"), tree("/b")], [left("/a"), left("/b", { stays: "changes" })]);
    expect(rooms).toHaveLength(1);
    expect(rooms[0]?.leaves).toEqual({ folders: 1, bytes: 100 });
    expect(freeableIn(rooms)).toBe(160);
  });

  it("frees nothing of a shift at work, and only build output of one that is not finished", () => {
    expect(freeableIn(roomByShift([tree("/a", { standing: "atWork" })], [left("/a")]))).toBe(0);
    expect(freeableIn(roomByShift([tree("/a", { standing: "open" })], [left("/a")]))).toBe(60);
  });

  it("lets no folder go with its shift while the settings keep them", () => {
    const rooms = roomByShift([tree("/a")], [left("/a")], true);
    expect(rooms[0]?.leaves).toEqual({ folders: 0, bytes: 0 });
    expect(freeableIn(rooms)).toBe(60);
  });
});
