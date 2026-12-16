import { ACTION_KINDS, NO_ARGUMENTS, RECEIPT_STATUSES } from "@contracts/catalog";
import type { Draft, DraftFields, DraftKind, DraftMove, LabelsResponse } from "@contracts/drafts";
import { DRAFT_KINDS, DRAFT_MOVES, DRAFT_STATES } from "@contracts/drafts";
import { QUERY_KEYS } from "@core/constants";
import { useFailureText } from "@shared/api/failure";
import { reportError } from "@shared/api/report-error";
import { enumOf, projectIdField, requiredTextArgument, textArgument, textListArgument } from "@shared/catalog/arguments";
import { clickCall, useAction, useCatalog } from "@shared/catalog/context";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { draftsToPlan, moveDraft, saveDraft } from "./api";

export const DRAFT_ACTIONS = { save: "draft.save", move: "draft.move", toPlan: "draft.to-plan" } as const;
type DraftAction = (typeof DRAFT_ACTIONS)[keyof typeof DRAFT_ACTIONS];

const TEXT_FIELDS = ["title", "body", "priority"] as const;
const LIST_FIELDS = ["tags", "after"] as const;

/** The fields an action's arguments name; one left out stays as it is. */
const fieldsOf = (args: Readonly<Record<string, unknown>>): DraftFields => ({
  ...Object.fromEntries(TEXT_FIELDS.filter((name) => args[name] !== undefined).map((name) => [name, textArgument(args[name])])),
  ...(args.kind === undefined ? {} : { kind: args.kind as DraftKind }),
  ...Object.fromEntries(LIST_FIELDS.filter((name) => args[name] !== undefined).map((name) => [name, textListArgument(args[name], name)])),
});

/** Lets the screen, and an agent through the catalog, write, change, plan, drop and reopen the project's drafts. */
export const useDraftActions = (projectId: string, drafts: readonly Draft[], labels: LabelsResponse): void => {
  const queryClient = useQueryClient();
  const ids = drafts.map((draft) => draft.id);
  const open = drafts.filter((draft) => draft.state === DRAFT_STATES.open).map((draft) => draft.id);
  const priorities = labels.priorities.map((label) => label.key);
  const changed = () => Promise.all([queryClient.invalidateQueries({ queryKey: QUERY_KEYS.drafts(projectId) }), queryClient.invalidateQueries({ queryKey: QUERY_KEYS.projectsOverview })]);
  const labelWords = labels.tags.map((label) => `${label.key}: ${label.when}`).join(" ");
  const changes = [ids.join("|"), open.join("|"), priorities.join("|"), labelWords, projectId];

  useAction(
    () => ({
      descriptor: {
        key: DRAFT_ACTIONS.save,
        kind: ACTION_KINDS.write,
        description: "Write a draft or an idea for a later shift, or change one. A draft's body holds the lines its plan item would have, with a Verify line; an idea is not worked out yet. Starts nothing.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            projectId: projectIdField(projectId),
            draftId: { type: "string", enum: ["", ...ids], description: "The draft to change; empty writes a new one." },
            title: { type: "string", description: "What it is, in a few words. Needed for a new one." },
            kind: { type: "string", enum: Object.values(DRAFT_KINDS), description: "A draft is ready to become a plan's item; an idea is not yet." },
            body: { type: "string", description: "The Markdown below the title." },
            priority: { type: "string", enum: ["", ...priorities], description: "How urgent it is; empty takes it off." },
            tags: { type: "array", items: { type: "string" }, description: `The tags it carries. ${labelWords}` },
            after: { type: "array", items: { type: "string" }, description: "The ids of the drafts that must be done first." },
          },
          required: ["projectId", "draftId"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const draftId = textArgument(args.draftId);
        const draft = await saveDraft(projectId, draftId === "" ? null : draftId, fieldsOf(args));
        await changed();
        return draft;
      },
    }),
    changes,
  );

  useAction(
    () => ({
      descriptor: {
        key: DRAFT_ACTIONS.toPlan,
        kind: ACTION_KINDS.write,
        description: "Put one or several drafts into a plan as its items, in the order named. A plan that is not there is started. Starts no shift.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            projectId: projectIdField(projectId),
            drafts: { type: "array", items: { type: "string", enum: enumOf(open) }, description: "The drafts, in order." },
            plan: { type: "string", description: "The plan's name, or a new one." },
          },
          required: ["projectId", "drafts", "plan"],
          additionalProperties: false,
        },
      },
      isAvailable: () => open.length > 0,
      run: async (args) => {
        const plan = requiredTextArgument(args, "plan");
        const taken = textListArgument(args.drafts, "drafts");
        await draftsToPlan(projectId, taken, plan);
        await Promise.all([changed(), queryClient.invalidateQueries({ queryKey: QUERY_KEYS.plans(projectId) })]);
        return { plan, drafts: taken };
      },
    }),
    changes,
  );

  useAction(
    () => ({
      descriptor: {
        key: DRAFT_ACTIONS.move,
        kind: ACTION_KINDS.write,
        description: "Drop a draft, keeping its file and the reason, or put a planned or dropped one back on the list.",
        projectArgument: "projectId",
        arguments: {
          type: "object",
          properties: {
            projectId: projectIdField(projectId),
            draftId: { type: "string", enum: enumOf(ids), description: "The draft." },
            move: { type: "string", enum: [...DRAFT_MOVES], description: "What to do with it." },
            reason: { type: "string", description: "Why it is dropped." },
          },
          required: ["projectId", "draftId", "move"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: async (args) => {
        const draft = await moveDraft(projectId, String(args.draftId), args.move as DraftMove, textArgument(args.reason));
        await changed();
        return draft;
      },
    }),
    changes,
  );
};

/** Runs one of the draft actions from a click, with why it did not go through in the person's words. */
export const useDraftAction = (key: DraftAction, onDone: () => void) => {
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const failureText = useFailureText();
  const sending = useMutation({
    mutationFn: (args: Readonly<Record<string, unknown>>) => catalog.execute(clickCall(key, args)),
    onError: (error) => { reportError(error, key); },
    onSuccess: (receipt) => { if (receipt.status === RECEIPT_STATUSES.executed) onDone(); },
  });
  const problem = (): string | null => {
    if (sending.error !== null) return failureText(sending.error);
    return sending.data !== undefined && sending.data.status !== RECEIPT_STATUSES.executed ? problemOf(sending.data) : null;
  };
  return { send: sending.mutate, pending: sending.isPending, problem: problem(), reset: sending.reset };
};
