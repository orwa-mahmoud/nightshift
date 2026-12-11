import type { ModelUsage, ProjectUsage, RunUsage, TeammateUsage, UsageFilter, UsageOverview, UsageTotals } from "../../../contracts/history.js";
import { addUsage, emptyUsage, usageOf, type SessionSpend } from "./sessions.js";

/** A session placed in the run, project and teammate the records name for it. */
export interface AttributedSession {
  readonly projectId: string;
  readonly projectName: string;
  readonly run: string;
  readonly filed: boolean;
  readonly teammate: string | null;
  readonly host: string | null;
  readonly model: string | null;
  /** When the session started, in epoch seconds; null when its line did not say. */
  readonly startedAt: number | null;
  readonly usage: UsageTotals;
}

const byText = (left: string, right: string): number => left.localeCompare(right);

const teammateOrder = (left: string | null, right: string | null): number => {
  if (left === right) return 0;
  if (left === null) return 1;
  if (right === null) return -1;
  return byText(left, right);
};

interface ModelBucket {
  host: string | null;
  totals: UsageTotals;
}

/**
 * Adds the sessions up. A session with no model stays in the totals and out of the model list,
 * so the model list never invents a model the line did not name.
 */
export const rollUp = (sessions: readonly AttributedSession[]): UsageOverview => {
  let total = emptyUsage();
  const projects = new Map<string, { name: string; totals: UsageTotals }>();
  const runs = new Map<string, { projectId: string; run: string; filed: boolean; teammate: string | null; totals: UsageTotals }>();
  const models = new Map<string, ModelBucket>();
  const teammates = new Map<string, UsageTotals>();
  let unassigned: UsageTotals | null = null;

  for (const session of sessions) {
    total = addUsage(total, session.usage);
    const project = projects.get(session.projectId);
    projects.set(session.projectId, {
      name: session.projectName,
      totals: addUsage(project?.totals ?? emptyUsage(), session.usage),
    });
    const runKey = `${session.projectId}\n${session.run}`;
    const run = runs.get(runKey);
    runs.set(runKey, {
      projectId: session.projectId,
      run: session.run,
      filed: run?.filed ?? session.filed,
      teammate: run?.teammate ?? session.teammate,
      totals: addUsage(run?.totals ?? emptyUsage(), session.usage),
    });
    if (session.model !== null) {
      const model = models.get(session.model);
      const host = model === undefined || model.host === session.host ? session.host : null;
      models.set(session.model, { host, totals: addUsage(model?.totals ?? emptyUsage(), session.usage) });
    }
    if (session.teammate === null) unassigned = addUsage(unassigned ?? emptyUsage(), session.usage);
    else teammates.set(session.teammate, addUsage(teammates.get(session.teammate) ?? emptyUsage(), session.usage));
  }

  const byProject: ProjectUsage[] = [...projects.entries()]
    .map(([projectId, project]) => ({ projectId, name: project.name, totals: project.totals }))
    .sort((left, right) => byText(left.name, right.name) || byText(left.projectId, right.projectId));
  const byRun: RunUsage[] = [...runs.values()].sort(
    (left, right) => byText(left.run, right.run) || byText(left.projectId, right.projectId),
  );
  const byModel: ModelUsage[] = [...models.entries()]
    .map(([model, bucket]) => ({ model, host: bucket.host, totals: bucket.totals }))
    .sort((left, right) => byText(left.model, right.model));
  const byTeammate: TeammateUsage[] = [
    ...[...teammates.entries()].map(([teammate, totals]) => ({ teammate, totals })),
    ...(unassigned === null ? [] : [{ teammate: null, totals: unassigned }]),
  ].sort((left, right) => teammateOrder(left.teammate, right.teammate));

  return { total, byProject, byRun, byModel, byTeammate, models: modelsOf(sessions) };
};

/** The models the sessions name, once each, in name order. */
export const modelsOf = (sessions: readonly AttributedSession[]): string[] =>
  [...new Set(sessions.map((session) => session.model).filter((model) => model !== null))].sort(byText);

/** A session that started inside the filter's period. With a bound set, a session whose start was never recorded cannot be placed and is left out. */
export const startedInPeriod = (session: AttributedSession, filter: UsageFilter): boolean => {
  if (filter.from === undefined && filter.to === undefined) return true;
  if (session.startedAt === null) return false;
  return (filter.from === undefined || session.startedAt >= filter.from) && (filter.to === undefined || session.startedAt < filter.to);
};

/** A session on one of the filter's models; an empty or missing list keeps every session. */
export const onFilteredModel = (session: AttributedSession, filter: UsageFilter): boolean =>
  filter.models === undefined || filter.models.length === 0 || (session.model !== null && filter.models.includes(session.model));

/** Usage of the sessions the filter keeps. The model list is the period's, so a model filter never hides the other models to choose from. */
export const rollUpFiltered = (sessions: readonly AttributedSession[], filter: UsageFilter): UsageOverview => {
  const inPeriod = sessions.filter((session) => startedInPeriod(session, filter));
  return { ...rollUp(inPeriod.filter((session) => onFilteredModel(session, filter))), models: modelsOf(inPeriod) };
};

export const attribute = (
  session: SessionSpend,
  place: { readonly projectId: string; readonly projectName: string; readonly run: string; readonly filed: boolean; readonly teammate: string | null },
): AttributedSession => ({
  projectId: place.projectId,
  projectName: place.projectName,
  run: session.run ?? place.run,
  filed: place.filed,
  teammate: place.teammate,
  host: session.host,
  model: session.model,
  startedAt: session.startedAt,
  usage: usageOf(session),
});
