/** Reads what a branch changed. Git only reads here; nothing is written. */
export interface DiffReader {
  /** The commit where `branch` left the checkout's current history. */
  mergeBase(cwd: string, branch: string): Promise<string>;
  diff(cwd: string, base: string, branch: string): Promise<{ readonly stat: string; readonly patch: string; readonly truncated: boolean }>;
}
