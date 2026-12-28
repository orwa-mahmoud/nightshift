import { type Running, RUNNING_KINDS, type WorktreeStays } from "@contracts/health";
import { SHIFT_PATHS, type ShiftSummary, type StrayCommit, type WorktreeChecks, type WorktreeChoice } from "@contracts/shifts";
import { QUERY_KEYS } from "@core/constants";
import { getJsonIfKnown } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useRunning } from "@shared/worktrees/running";
import { useQueries } from "@tanstack/react-query";

/** What was found in one worktree of a shift to archive that keeps its folder from going by itself. */
export interface Finding {
  /** Stands for exactly what was found, so a choice about it holds only while it stays so. */
  readonly key: string;
  readonly path: string;
  readonly running: readonly Running[];
  readonly files: readonly string[];
  readonly commits: readonly StrayCommit[];
  /** Why the folder stays whatever is chosen, when Git or its records say so. */
  readonly stays: WorktreeStays | null;
  /** The person's setting keeps every worktree. */
  readonly kept: boolean;
  readonly approval: string | null;
}

/** What was found for one shift. */
export interface Findings {
  readonly found: readonly Finding[];
  readonly reading: boolean;
  /** It could not be read: a folder that holds something then stays. */
  readonly unread: boolean;
  /** The person's setting keeps every worktree of the shift. */
  readonly kept: boolean;
}

export const programsOf = ({ running }: Finding): readonly Running[] => running.filter(({ kind }) => kind === RUNNING_KINDS.program);

/** Whether the person can choose that the folder goes: nothing holds it that only they can end elsewhere. */
export const canGo = (finding: Finding): boolean => !finding.kept && finding.stays === null && programsOf(finding).length === finding.running.length;

const isWorthSaying = ({ running, files, commits, stays, kept }: Finding): boolean => running.length > 0 || (!kept && files.length + commits.length > 0) || (!kept && stays !== null);

const findingsOf = (checks: WorktreeChecks | null, running: readonly Running[]): readonly Finding[] => {
  const own = checks?.worktrees ?? [];
  const paths = [...new Set([...own.map(({ path }) => path), ...running.map(({ worktree }) => worktree)])];
  return paths
    .map((path): Finding => {
      const check = own.find((each) => each.path === path);
      const here = running.filter(({ worktree }) => worktree === path);
      const files = check?.loss?.files ?? [];
      const commits = check?.commits ?? [];
      const approval = files.length === 0 ? null : (check?.loss?.approval ?? null);
      return { key: [path, ...here.map(({ id }) => id), ...commits.map(({ commit }) => commit), approval ?? ""].join("|"), path, running: here, files, commits, stays: check?.stays ?? null, kept: checks?.goes === false, approval };
    })
    .filter(isWorthSaying);
};

/** What the worktrees of `shifts` hold and what runs from them, by the shift's id, while it is `wanted`. */
export const useWorktreeFindings = (projectId: string, shifts: readonly ShiftSummary[], wanted: boolean): ReadonlyMap<string, Findings> => {
  const running = useRunning(projectId, wanted);
  const checks = useQueries({
    queries: shifts.map(({ id: shiftId }) => ({
      queryKey: QUERY_KEYS.worktreeChecks(projectId, shiftId),
      queryFn: ({ signal }: { signal: AbortSignal }) => getJsonIfKnown<WorktreeChecks>(fillPath(SHIFT_PATHS.worktreeChecks, { projectId, shiftId }), signal),
      enabled: wanted,
      // Files change while the window is closed: what it held then says nothing now.
      gcTime: 0,
    })),
  });
  return new Map(
    shifts.map(({ id }, at) => {
      const check = checks[at];
      const own = (running.data?.running ?? []).filter(({ shiftId }) => shiftId === id);
      return [id, { found: findingsOf(check?.data ?? null, own), reading: wanted && (check?.isPending === true || running.isPending), unread: running.isError || check?.isError === true, kept: check?.data?.goes === false }];
    }),
  );
};

/** What the request says of `finding`, as the person chose; nothing for a folder that stays by itself. */
export const worktreeChoice = (finding: Finding, stays: boolean | undefined): readonly WorktreeChoice[] => {
  const { path, commits, approval } = finding;
  if (stays === undefined || !canGo(finding)) return [];
  if (stays) return [{ path, stays }];
  return [{ path, stays, programs: programsOf(finding).map(({ id }) => id), commits: commits.map(({ commit }) => commit), ...(approval === null ? {} : { approval }) }];
};
