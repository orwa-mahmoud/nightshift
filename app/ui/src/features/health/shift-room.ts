import { STORAGE_STANDING, type Freed, type LeftWorktree, type StorageGives, type StoragePiece, type StorageStanding, type StorageTree } from "@contracts/health";
import { givenBack } from "@shared/freed";
import { goesWithShift, isRemovable } from "@shared/worktrees/api";

/** What the worktrees of one shift take of the disk, and what can give it back. */
export interface ShiftRoom {
  readonly key: string;
  readonly title: string;
  readonly shiftId: string | null;
  readonly standing: StorageStanding;
  /** The folder of each of its worktrees. */
  readonly paths: readonly string[];
  readonly bytes: number;
  /** Whether build output in one of them is being cleared now. */
  readonly clearing: boolean;
  /** The worktrees whose build output can be cleared, and how much of it there is. */
  readonly clearable: readonly StorageTree[];
  readonly build: number;
  /** What clearing that build output gives back. */
  readonly cleared: Freed;
  /** What goes when the shift is archived: worktrees that nothing keeps. */
  readonly leaves: { readonly folders: number; readonly freed: Freed };
  /** The worktrees that archiving asks about or leaves, each with its reason. */
  readonly staying: readonly LeftWorktree[];
  /** The worktrees an archived shift left that can be taken away now. */
  readonly removable: readonly LeftWorktree[];
  /** Whether all of it together takes a piece: a whole worktree that can go, else its build output. */
  readonly goes: (piece: StoragePiece) => boolean;
}

/** Whether what a build makes again in this worktree can be cleared: there is some, and no shift works in it. */
export const isClearable = (tree: StorageTree): boolean => tree.build > 0 && tree.standing !== STORAGE_STANDING.atWork;

const sum = (sizes: readonly number[]): number => sizes.reduce((total, size) => total + size, 0);

const roomOf = (key: string, trees: readonly [StorageTree, ...StorageTree[]], left: ReadonlyMap<string, LeftWorktree>, gives: readonly StorageGives[], keepsFolders: boolean): ShiftRoom => {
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
  const builds = new Set(clearable.map((tree) => tree.path));
  const leaving = new Set(going.map(({ tree }) => tree.path));
  return {
    key,
    title: first.shift,
    shiftId: first.shiftId,
    standing: first.standing,
    paths: trees.map((tree) => tree.path),
    bytes: sum(trees.map((tree) => tree.bytes)),
    clearing: trees.some((tree) => tree.clearing),
    clearable,
    build: sum(clearable.map((tree) => tree.build)),
    cleared: givenBack(gives, ({ path, build }) => build && builds.has(path)),
    leaves: { folders: going.length, freed: givenBack(gives, ({ path }) => leaving.has(path)) },
    staying: known.filter(({ worktree }) => !goesWithShift(worktree)).map(({ worktree }) => worktree),
    removable: removable.map(({ worktree }) => worktree),
    goes: ({ path, build }) => whole.has(path) || (build && builds.has(path)),
  };
};

/** The shifts whose worktrees take room, the largest first; a worktree that takes none is left out. With `keepsFolders`, the settings keep every worktree when its shift is archived. */
export const roomByShift = (trees: readonly StorageTree[], left: readonly LeftWorktree[], gives: readonly StorageGives[], keepsFolders = false): readonly ShiftRoom[] => {
  const byPath = new Map(left.map((worktree) => [worktree.path, worktree]));
  const byShift = new Map<string, [StorageTree, ...StorageTree[]]>();
  for (const tree of trees.filter(({ bytes }) => bytes > 0)) {
    const key = tree.shiftId ?? tree.shift;
    const held = byShift.get(key);
    if (held === undefined) byShift.set(key, [tree]);
    else held.push(tree);
  }
  return [...byShift].map(([key, held]) => roomOf(key, held, byPath, gives, keepsFolders)).toSorted((one, other) => other.bytes - one.bytes);
};

/** What the page can give back now, over every shift. */
export const freeableIn = (rooms: readonly ShiftRoom[], gives: readonly StorageGives[]): Freed => givenBack(gives, (piece) => rooms.some(({ goes }) => goes(piece)));
