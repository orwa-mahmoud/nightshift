import type { Freed, LeftWorktree, StorageGives, StorageTree } from "@contracts/health";
import { describe, expect, it } from "vitest";
import { freeableIn, roomByShift } from "./shift-room";

const tree = (path: string, over: Partial<StorageTree> = {}): StorageTree => ({ path, bytes: 100, build: 60, clearing: false, shift: "Night", shiftId: "night", standing: "finished", ...over });
const left = (path: string, over: Partial<LeftWorktree> = {}): LeftWorktree => ({ path, branch: "b", shift: "Night", shiftId: "night", archived: false, bytes: 100, stays: null, files: [], loss: null, ...over });

const exactly = (bytes: number): Freed => ({ least: bytes, most: bytes });
/** Each worktree's build output and the rest of it, shared with nothing. */
const givesOf = (...paths: string[]): StorageGives[] => paths.flatMap((path) => [{ pieces: [{ path, build: true }], freed: exactly(60) }, { pieces: [{ path, build: false }], freed: exactly(40) }]);

describe("the room shifts take", () => {
  it("counts a folder that goes whole once, and only the build output of one that stays", () => {
    const gives = givesOf("/a", "/b");
    const rooms = roomByShift([tree("/a"), tree("/b")], [left("/a"), left("/b", { stays: "changes" })], gives);
    expect(rooms).toHaveLength(1);
    expect(rooms[0]?.leaves).toEqual({ folders: 1, freed: exactly(100) });
    expect(freeableIn(rooms, gives)).toEqual(exactly(160));
  });

  it("frees nothing of a shift at work, and only build output of one that is not finished", () => {
    const gives = givesOf("/a");
    expect(freeableIn(roomByShift([tree("/a", { standing: "atWork" })], [left("/a")], gives), gives)).toEqual(exactly(0));
    expect(freeableIn(roomByShift([tree("/a", { standing: "open" })], [left("/a")], gives), gives)).toEqual(exactly(60));
  });

  it("lets no folder go with its shift while the settings keep them", () => {
    const gives = givesOf("/a");
    const rooms = roomByShift([tree("/a")], [left("/a")], gives, true);
    expect(rooms[0]?.leaves).toEqual({ folders: 0, freed: exactly(0) });
    expect(freeableIn(rooms, gives)).toEqual(exactly(60));
  });

  it("frees what two shifts share only when both can be cleared", () => {
    const gives: StorageGives[] = [{ pieces: [{ path: "/a", build: true }, { path: "/b", build: true }], freed: exactly(50) }];
    const dusk = tree("/b", { shift: "Dusk", shiftId: "dusk" });
    const both = roomByShift([tree("/a"), dusk], [], gives);
    expect(both.map(({ cleared }) => cleared)).toEqual([exactly(0), exactly(0)]);
    expect(freeableIn(both, gives)).toEqual(exactly(50));
    expect(freeableIn(roomByShift([tree("/a"), { ...dusk, standing: "atWork" }], [], gives), gives)).toEqual(exactly(0));
  });
});
