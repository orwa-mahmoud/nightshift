import type { DraftsResponse } from "@contracts/drafts";
import { DRAFT_PATHS } from "@contracts/drafts";
import type { FindingsResponse } from "@contracts/findings";
import { FINDING_PATHS } from "@contracts/findings";
import type { PlansResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import type { ShiftsResponse } from "@contracts/shifts";
import { SHIFT_PATHS } from "@contracts/shifts";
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
  findingId: async (_client, projectId) => (await getJson<FindingsResponse>(fillPath(FINDING_PATHS.findings, { projectId }))).findings.map((finding) => [finding.id, finding.title]),
  planKey: async (_client, projectId) => (await getJson<PlansResponse>(fillPath(PLAN_PATHS.plans, { projectId }))).plans.map((plan) => [plan.key, plan.name]),
  item: async (_client, projectId, args) =>
    (await getJson<PlansResponse>(fillPath(PLAN_PATHS.plans, { projectId }))).plans
      .filter((plan) => plan.key === args.planKey)
      .flatMap((plan) => plan.items.flatMap((item) => [...(item.id === null ? [] : [[item.id, item.title] as const]), [String(item.number), item.title] as const])),
  shiftId: async (_client, projectId) => (await getJson<ShiftsResponse>(fillPath(SHIFT_PATHS.shifts, { projectId }))).shifts.map((shift) => [shift.id, shift.title]),
};

/** The arguments that name a record, so they read as its title and never as an id. */
export const NAMES_A_RECORD: readonly string[] = Object.keys(TITLES);

/** The titles of the records a call acts on, in plain text; one that is not there keeps its id. */
export const recordNames = async (client: QueryClient, projectId: string, args: Args): Promise<readonly string[]> => {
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
