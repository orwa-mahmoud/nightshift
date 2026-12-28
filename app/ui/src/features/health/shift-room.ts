import { STORAGE_STANDING, type LeftWorktree, type StorageStanding, type StorageTree } from "@contracts/health";
import { goesWithShift, isRemovable } from "@shared/worktrees/api";

/** What the worktrees of one shift take of the disk, and what can give it back. */
export interface ShiftRoom {
  readonly key: string;
  readonly title: string;
  readonly shiftId: string | null;
  readonly standing: StorageStanding;
  readonly folders: number;
  readonly bytes: number;
  /** The worktrees whose build output can be cleared, and how much of it there is. */
  readonly clearable: readonly StorageTree[];
  readonly build: number;
  /** What goes when the shift is archived: worktrees that nothing keeps. */
  readonly leaves: { readonly folders: number; readonly bytes: number };
  /** The worktrees that archiving asks about or leaves, each with its reason. */
  readonly staying: readonly LeftWorktree[];
  /** The worktrees an archived shift left that can be taken away now. */
  readonly removable: readonly LeftWorktree[];
  /** The most of `bytes` that all of it together gives back: a whole worktree that can go, else its build output. */
  readonly freeable: number;
}

/** Whether what a build makes again in this worktree can be cleared: there is some, and no shift works in it. */
export const isClearable = (tree: StorageTree): boolean => tree.build > 0 && tree.standing !== STORAGE_STANDING.atWork;

const sum = (sizes: readonly number[]): number => sizes.reduce((total, size) => total + size, 0);

const roomOf = (key: string, trees: readonly [StorageTree, ...StorageTree[]], left: ReadonlyMap<string, LeftWorktree>, keepsFolders: boolean): ShiftRoom => {
  const [first] = trees;
  const clearable = trees.filter(isClearable);
  const known = trees.flatMap((tree) => {
    const worktree = left.get(tree.path);
    return worktree === undefined ? [] : [{ tree, worktree }];
  });
  const isOver = first.standing === STORAGE_STANDING.finished || first.standing === STORAGE_STANDING.archived;
  const going = isOver && !keepsFolders ? known.filter(({ worktree }) => goesWithShift(worktree)) : [];
  const removable = first.standing === STORAGE_STANDING.archived ? known.filter(({ worktree }) => isRemovable(worktree)) : [];
  const whole = new Set([...going, ...removable].map(({ tree }) => tree.path));
  const buildOf = (tree: StorageTree): number => (isClearable(tree) ? tree.build : 0);
  return {
    key,
    title: first.shift,
    shiftId: first.shiftId,
    standing: first.standing,
    folders: trees.length,
    bytes: sum(trees.map((tree) => tree.bytes)),
    clearable,
    build: sum(clearable.map((tree) => tree.build)),
    leaves: { folders: going.length, bytes: sum(going.map(({ tree }) => tree.bytes)) },
    staying: known.filter(({ worktree }) => !goesWithShift(worktree)).map(({ worktree }) => worktree),
    removable: removable.map(({ worktree }) => worktree),
    freeable: sum(trees.map((tree) => (whole.has(tree.path) ? tree.bytes : buildOf(tree)))),
  };
};

/** The shifts whose worktrees take room, the largest first; a worktree that takes none is left out. With `keepsFolders`, the settings keep every worktree when its shift is archived. */
export const roomByShift = (trees: readonly StorageTree[], left: readonly LeftWorktree[], keepsFolders = false): readonly ShiftRoom[] => {
  const byPath = new Map(left.map((worktree) => [worktree.path, worktree]));
  const byShift = new Map<string, [StorageTree, ...StorageTree[]]>();
  for (const tree of trees.filter(({ bytes }) => bytes > 0)) {
    const key = tree.shiftId ?? tree.shift;
    const held = byShift.get(key);
    if (held === undefined) byShift.set(key, [tree]);
    else held.push(tree);
  }
  return [...byShift].map(([key, held]) => roomOf(key, held, byPath, keepsFolders)).toSorted((one, other) => other.bytes - one.bytes);
};

/** The most the page can give back now, over every shift. */
export const freeableIn = (rooms: readonly ShiftRoom[]): number => sum(rooms.map(({ freeable }) => freeable));
