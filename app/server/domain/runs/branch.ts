import { textOrNull } from "../text.js";
/** Where a run's work lives: its branch, the commit it started from, and the checkout that holds them. */
export interface RunBranch {
  readonly branch: string;
  readonly base: string | null;
  readonly checkout: string | null;
}

const fieldsOf = (text: string): Readonly<Record<string, string>> =>
  Object.fromEntries(
    text
      .split(/\r?\n/)
      .map((line) => /^([a-z]+)=(.*)$/.exec(line.trim()))
      .filter((match): match is RegExpExecArray => match !== null)
      .map((match) => [match[1] ?? "", (match[2] ?? "").trim()]),
  );

/**
 * A run's branch from its records: `run/shift-worktree` (`branch=`, `base=`, `checkout=` lines) for a
 * run in its own worktree, or `run/branch` (the name alone) for a filed run. Null when neither names one.
 */
export const runBranchOf = (shiftWorktree: string | null, branchFile: string | null): RunBranch | null => {
  if (shiftWorktree !== null) {
    const fields = fieldsOf(shiftWorktree);
    const branch = fields.branch ?? "";
    if (branch !== "") return { branch, base: textOrNull(fields.base), checkout: textOrNull(fields.checkout) };
  }
  const named = textOrNull(branchFile?.trim());
  return named === null ? null : { branch: named, base: null, checkout: null };
};
