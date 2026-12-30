import type { DeleteShiftRequest, ShiftDeletePreview } from "@contracts/shifts";

type Worktree = ShiftDeletePreview["worktrees"][number];
type Branch = ShiftDeletePreview["branches"][number];

/** What the owner ticked to go with the shift: worktrees and uncommitted work by the worktree's path, branches by name. */
export interface Ticked {
  readonly worktrees: readonly string[];
  readonly uncommitted: readonly string[];
  readonly branches: readonly string[];
}

/** Nothing goes with a shift until it is ticked. */
export const NOTHING_TICKED: Ticked = { worktrees: [], uncommitted: [], branches: [] };

/** Whether a worktree may be ticked: what is committed nowhere in it must be given up first. */
export const canTakeWorktree = ({ path, uncommitted }: Worktree, ticked: Ticked): boolean => uncommitted.length === 0 || ticked.uncommitted.includes(path);

/** The worktree a branch is still checked out in while it stays; undefined when the branch may go. */
export const holderOf = ({ name }: Branch, { worktrees }: ShiftDeletePreview, ticked: Ticked): Worktree | undefined => worktrees.find(({ path, branch }) => branch === name && !ticked.worktrees.includes(path));

/** `ticked` without what cannot go as the preview stands: a worktree whose work was not given up, and a branch that is checked out in one that stays. */
export const allowed = (preview: ShiftDeletePreview, ticked: Ticked): Ticked => {
  const uncommitted = preview.worktrees.filter((each) => each.uncommitted.length > 0 && ticked.uncommitted.includes(each.path)).map(({ path }) => path);
  const worktrees = preview.worktrees.filter((each) => ticked.worktrees.includes(each.path) && canTakeWorktree(each, { ...ticked, uncommitted })).map(({ path }) => path);
  const branches = preview.branches.filter((each) => ticked.branches.includes(each.name) && holderOf(each, preview, { ...ticked, worktrees }) === undefined).map(({ name }) => name);
  return { worktrees, uncommitted, branches };
};

/** The request that deletes the shift as it was ticked, naming the uncommitted files the window showed. */
export const deletionOf = (preview: ShiftDeletePreview, ticked: Ticked): DeleteShiftRequest => ({
  name: preview.name,
  ...ticked,
  shownUncommitted: preview.worktrees.filter(({ path }) => ticked.uncommitted.includes(path)).map(({ path, uncommitted }) => ({ path, files: uncommitted })),
});
