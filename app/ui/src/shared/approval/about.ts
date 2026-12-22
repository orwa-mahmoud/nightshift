import type { ActionCall, ActionDescriptor, AskAbout } from "@contracts/catalog";
import type { DraftsResponse } from "@contracts/drafts";
import { DRAFT_PATHS } from "@contracts/drafts";
import type { FindingsResponse } from "@contracts/findings";
import { FINDING_PATHS } from "@contracts/findings";
import type { PlansResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import { SHIFT_PATHS, type ShiftDetail } from "@contracts/shifts";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { decisionsQuery } from "@shared/decisions/use-open-decisions";
import { parseInline, plainText } from "@shared/markdown/parse";
import type { QueryClient } from "@tanstack/react-query";

type Args = Readonly<Record<string, unknown>>;

const plain = (title: string): string => plainText(parseInline(title));

/** How a call's argument that names records by id is read as their titles. */
const TITLES: Readonly<Record<string, (client: QueryClient, projectId: string, args: Args) => Promise<readonly (readonly [string, string])[]>>> = {
  decisionId: async (client, projectId) => (await client.query(decisionsQuery(projectId))).decisions.map((decision) => [decision.id, decision.title]),
  draftId: async (_client, projectId) => (await getJson<DraftsResponse>(fillPath(DRAFT_PATHS.drafts, { projectId }))).drafts.map((draft) => [draft.id, draft.title]),
  drafts: async (client, projectId) => (await TITLES.draftId?.(client, projectId, {})) ?? [],
  after: async (client, projectId) => (await TITLES.draftId?.(client, projectId, {})) ?? [],
  draftIds: async (client, projectId) => (await TITLES.draftId?.(client, projectId, {})) ?? [],
  findingIds: async (client, projectId) => (await TITLES.findingId?.(client, projectId, {})) ?? [],
  findingId: async (_client, projectId) => (await getJson<FindingsResponse>(fillPath(FINDING_PATHS.findings, { projectId }))).findings.map((finding) => [finding.id, finding.title]),
  planKey: async (_client, projectId) => (await getJson<PlansResponse>(fillPath(PLAN_PATHS.plans, { projectId }))).plans.map((plan) => [plan.key, plan.name]),
  item: async (_client, projectId, args) =>
    (await getJson<PlansResponse>(fillPath(PLAN_PATHS.plans, { projectId }))).plans
      .filter((plan) => plan.key === args.planKey)
      .flatMap((plan) => plan.items.flatMap((item) => [...(item.id === null ? [] : [[item.id, item.title] as const]), [String(item.number), item.title] as const])),
};

/** The arguments that name a record, so they read as its title and never as an id. */
export const NAMES_A_RECORD: readonly string[] = Object.keys(TITLES);

/** The titles of the records a call acts on, in plain text; one that is not there keeps its id. */
const recordNames = async (client: QueryClient, projectId: string, args: Args): Promise<readonly string[]> => {
  const named = NAMES_A_RECORD.filter((name) => args[name] !== undefined && args[name] !== "");
  const all = await Promise.all(
    named.map(async (name) => {
      const titles = new Map(await TITLES[name]?.(client, projectId, args));
      const ids = [args[name]].flat().filter((id) => typeof id === "string" || typeof id === "number").map(String);
      return ids.map((id) => plain(titles.get(id) ?? id));
    }),
  );
  return all.flat();
};

/** The shift a call acts on: the one its arguments name, or the open one of the screen it belongs to. */
export const shiftOf = (call: ActionCall, descriptor: ActionDescriptor): string | null =>
  [call.args.shiftId, descriptor.on?.shiftId].find((id): id is string => typeof id === "string" && id !== "") ?? null;

/** The project a call acts on: the one it names, or else its session's own. */
export const projectOf = (call: ActionCall, descriptor: ActionDescriptor, sessionProject: string | null): string | null =>
  [call.args[descriptor.projectArgument ?? "projectId"], descriptor.on?.projectId].find((id): id is string => typeof id === "string" && id !== "") ?? sessionProject;

/** What a call acts on, by the names a person knows. */
export const aboutOf = async (client: QueryClient, call: ActionCall, descriptor: ActionDescriptor, sessionProject: string | null): Promise<AskAbout> => {
  const projectId = projectOf(call, descriptor, sessionProject);
  if (projectId === null) return { projectId, records: [], subject: null };
  const records = await recordNames(client, projectId, call.args);
  const shiftId = shiftOf(call, descriptor);
  const shift = records.length > 0 || shiftId === null ? null : plain((await getJson<ShiftDetail>(fillPath(SHIFT_PATHS.shift, { projectId, shiftId }))).title);
  const given = [call.args.title, call.args.name].find((said): said is string => typeof said === "string" && said !== "");
  return { projectId, records, subject: records.length > 0 ? records.join(", ") : (shift ?? given ?? null) };
};
