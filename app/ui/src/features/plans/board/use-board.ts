import type { BoardDetail } from "@contracts/board";
import { BOARD_DISPATCH_ACTION, BOARD_ERROR_CODES, PROPOSAL_SCOPES, PROPOSAL_STATES, ROUTE_MODES } from "@contracts/board";
import { ACTION_KINDS, type ActionDescriptor, type ArgumentField, type ArgumentSchema, NO_ARGUMENTS } from "@contracts/catalog";
import { QUERY_KEYS } from "@core/constants";
import { useAction } from "@shared/catalog/context";
import { enumOf, requiredTextArgument, textArgument, wholeNumberArgument } from "@shared/catalog/arguments";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { startSeatOfChoice } from "../api";
import { optionalTexts } from "../council/requests";
import { changeBoard, refusalOf } from "./api";
import { type BoardEdit, modeArgument, scopeArgument, STAGES, stageArgument, stagesArgument, stateArgument } from "./requests";
import type { PlanParts } from "./target";
import { takeAnswer } from "@shared/api/take-answer";

/** The changes that write the plan, or start it as a shift. */
const PLAN_CHANGES: ReadonlySet<BoardEdit["op"]> = new Set<BoardEdit["op"]>(["accept", "moveItem", "dispatch"]);

/**
 * Sends one change to the board, made from the board revision the screen holds, and keeps the
 * board the answer carries: the board after the change, or the board as it stands when the change
 * was refused for being made from an older one. A change that reaches the plan is done once the plan
 * is read again, so the next one is made from the plan as it stands; a dispatch reads the shifts
 * again too. `byPerson` marks the person's own click; a dispatch without it is a representative's,
 * weighed against the delegations.
 */
export const useBoardChange = (projectId: string, planKey: string) => {
  const queryClient = useQueryClient();
  return useCallback(
    async (edit: BoardEdit, byPerson = false): Promise<BoardDetail> => {
      const key = QUERY_KEYS.board(projectId, planKey);
      const current = queryClient.getQueryData<BoardDetail>(key);
      if (current === undefined) throw new Error(`the board of plan ${planKey} has not been read yet`);
      let answered: BoardDetail | null = null;
      try {
        answered = await changeBoard(projectId, planKey, { ...edit, boardRevision: current.revision }, byPerson);
        return answered;
      } catch (cause) {
        const refusal = refusalOf(cause);
        answered = refusal?.board ?? null;
        if (refusal?.error === BOARD_ERROR_CODES.planChanged) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.plan(projectId, planKey) });
        throw cause;
      } finally {
        if (answered === null) void queryClient.invalidateQueries({ queryKey: key });
        else takeAnswer(queryClient, key, answered);
        if (edit.op === "dispatch") void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.shifts(projectId) });
        if (PLAN_CHANGES.has(edit.op)) await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.plan(projectId, planKey) });
      }
    },
    [queryClient, projectId, planKey],
  );
};

export type BoardChanger = ReturnType<typeof useBoardChange>;

const optionalText = (args: Readonly<Record<string, unknown>>, name: string): string | undefined => {
  const value = args[name];
  if (value === undefined || value === "") return undefined;
  if (typeof value !== "string") throw new Error(`${name} must be text`);
  return value;
};

/** The board's changes for the assistant, the same ones the screen's controls send. */
export const useBoardActions = (board: BoardDetail | undefined, change: BoardChanger, startValues: readonly string[], parts: PlanParts | null) => {
  const ids = board?.proposals.map((proposal) => proposal.id) ?? [];
  const idArg = { type: "string" as const, enum: enumOf(ids), description: "The proposal's id." };
  const partValues = parts === null ? [] : [...parts.headings, ...parts.items].map((part) => part.value);
  const known = board !== undefined;
  const hasProposals = ids.length > 0;
  const planRevision = board?.planRevision ?? null;
  const revision = board?.revision;
  const write = ACTION_KINDS.write;
  /** What each of these acts on, for the person who is asked about it. */
  const on: Pick<ActionDescriptor, "on"> = board === undefined ? {} : { on: { projectId: board.projectId, planKey: board.planKey } };
  const object = (properties: Readonly<Record<string, ArgumentField>>, required: readonly string[]): ArgumentSchema => ({ type: "object", properties, required, additionalProperties: false });
  /** Arguments that nest, such as a list, go as a full JSON schema the board's own readers check. */
  const nested = (properties: Readonly<Record<string, unknown>>, required: readonly string[]) => ({ arguments: NO_ARGUMENTS, jsonSchema: { type: "object", properties, required, additionalProperties: false } });
  const stageArg = { type: "string", enum: STAGES, description: "A stage." };
  const needsPlan = () => {
    if (planRevision === null) throw new Error("the plan has no revision to act on yet");
    return planRevision;
  };

  useAction(
    () => ({
      descriptor: {
        key: "board.add",
        kind: write,
        ...on,
        description: "Put a proposal on the open plan's board, apart from the plan: an idea (a new item), a section of the plan (its target is the heading or item id), or the whole plan. A section or plan proposal is written as the edits it makes.",
        arguments: object(
          { title: { type: "string", description: "What the proposal is called." }, text: { type: "string", description: "The proposal: a new item's text, or the edits it makes." }, scope: { type: "string", enum: Object.values(PROPOSAL_SCOPES), description: "What it is about." }, target: { type: "string", enum: enumOf(partValues), description: "The heading or item id it changes; a section proposal always names one." } },
          ["title", "text", "scope"],
        ),
      },
      isAvailable: () => known,
      run: (args) => {
        const target = optionalText(args, "target");
        return change({ op: "add", title: requiredTextArgument(args, "title"), text: requiredTextArgument(args, "text"), scope: scopeArgument(args.scope), ...(target === undefined ? {} : { target }) });
      },
    }),
    [change, known, partValues.join("|")],
  );

  useAction(
    () => ({
      descriptor: { key: "board.revise", kind: write, ...on, description: "Write a new revision of a proposal on the board; earlier revisions stay to compare.", arguments: object({ id: idArg, text: { type: "string", description: "The revision's whole text." } }, ["id", "text"]) },
      isAvailable: () => hasProposals,
      run: (args) => change({ op: "revise", id: requiredTextArgument(args, "id"), text: requiredTextArgument(args, "text") }),
    }),
    [change, ids.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "board.route",
        kind: write,
        ...on,
        description: "Send a proposal's latest revision to the council participants named, for one stage: each on its own, together, or one after another in the order named.",
        ...nested({ id: idArg, stage: stageArg, to: { type: "array", items: { type: "string" }, minItems: 1, description: "Participant ids." }, mode: { type: "string", enum: Object.values(ROUTE_MODES) } }, ["id", "stage", "to", "mode"]),
      },
      isAvailable: () => hasProposals && board?.councilId !== null,
      run: (args) => {
        const to = optionalTexts(args, "to") ?? [];
        if (to.length === 0) throw new Error("to must name at least one participant");
        return change({ op: "route", id: requiredTextArgument(args, "id"), stage: stageArgument(args.stage, "stage"), to, mode: modeArgument(args.mode) });
      },
    }),
    [change, ids.join("|"), board?.councilId],
  );

  useAction(
    () => ({
      descriptor: {
        key: "board.state",
        kind: write,
        ...on,
        description: "Set a proposal aside, keep it for later, or open it again on the board. Accepting it into the plan is board.accept.",
        arguments: object({ id: idArg, state: { type: "string", enum: [PROPOSAL_STATES.open, PROPOSAL_STATES.later, PROPOSAL_STATES.setAside], description: "Where it goes." } }, ["id", "state"]),
      },
      isAvailable: () => hasProposals,
      run: (args) => {
        const state = stateArgument(args.state);
        if (state === PROPOSAL_STATES.accepted) throw new Error("a proposal is accepted with board.accept, which writes it into the plan");
        return change({ op: "state", id: requiredTextArgument(args, "id"), state });
      },
    }),
    [change, ids.join("|")],
  );

  useAction(
    () => ({
      descriptor: { key: "board.move", kind: write, ...on, description: "Move a proposal to another place in the board's order; only positions change.", arguments: object({ id: idArg, to: { type: "number", minimum: 0, description: "The position it takes." } }, ["id", "to"]) },
      isAvailable: () => hasProposals,
      run: (args) => change({ op: "move", id: requiredTextArgument(args, "id"), to: wholeNumberArgument(args, "to") }),
    }),
    [change, ids.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "board.workflow",
        kind: write,
        ...on,
        description: "Set the stages of the board, or of one proposal, in order: any stage any number of times, or none. For a proposal, null follows the board's stages again.",
        ...nested({ id: { ...idArg, description: "The proposal's id; left out, the board's own stages." }, stages: { type: ["array", "null"], items: stageArg } }, ["stages"]),
      },
      isAvailable: () => known,
      run: (args) => {
        const id = optionalText(args, "id");
        const stages = stagesArgument(args.stages);
        if (id === undefined && stages === null) throw new Error("the board's own stages are a list; only a proposal follows another's");
        return change({ op: "workflow", ...(id === undefined ? {} : { id }), stages });
      },
    }),
    [change, ids.join("|"), known],
  );

  useAction(
    () => ({
      descriptor: { key: "board.moveItem", kind: write, ...on, description: "Move one of the plan's open items to another place among the open items. Its id, assignments and links stay as written and what waits for it still does; the proposed order then flags what the new place leaves unmet.", arguments: object({ itemId: { type: "string", description: "The item's id, or its place in the list from 1 while it has none." }, to: { type: "number", minimum: 0, description: "The place it takes among the plan's open items, from 0." } }, ["itemId", "to"]) },
      isAvailable: () => planRevision !== null,
      run: (args) => change({ op: "moveItem", itemId: requiredTextArgument(args, "itemId"), to: wholeNumberArgument(args, "to"), planRevision: needsPlan() }),
    }),
    [change, planRevision],
  );

  useAction(
    () => ({
      descriptor: { key: "board.accept", kind: write, ...on, description: "Accept a proposal: its latest revision is written into the plan at the plan's revision now, keeping item ids.", arguments: object({ id: idArg }, ["id"]) },
      isAvailable: () => hasProposals && planRevision !== null,
      run: (args) => change({ op: "accept", id: requiredTextArgument(args, "id"), planRevision: needsPlan() }),
    }),
    [change, ids.join("|"), planRevision],
  );

  useAction(
    () => ({
      descriptor: {
        key: "board.combine",
        kind: write,
        ...on,
        description: "Combine proposals of one scope into one new proposal; the originals are set aside.",
        ...nested({ ids: { type: "array", items: idArg, minItems: 2 }, title: { type: "string" }, text: { type: "string" } }, ["ids", "title", "text"]),
      },
      isAvailable: () => ids.length > 1,
      run: (args) => {
        const combined = optionalTexts(args, "ids") ?? [];
        if (combined.length < 2) throw new Error("ids must name at least two proposals");
        return change({ op: "combine", ids: combined, title: requiredTextArgument(args, "title"), text: requiredTextArgument(args, "text") });
      },
    }),
    [change, ids.join("|")],
  );

  useAction(
    () => ({
      descriptor: { key: "board.approve", kind: write, ...on, description: "Approve the plan's revision now for launch. Approval launches nothing.", arguments: NO_ARGUMENTS },
      isAvailable: () => planRevision !== null,
      run: () => change({ op: "approve", planRevision: needsPlan() }),
    }),
    [change, planRevision],
  );

  useAction(
    () => ({
      descriptor: {
        key: BOARD_DISPATCH_ACTION,
        kind: write,
        ...on,
        description: "Dispatch the approved revision of the plan once, through its Start, on the seat named. Refused when the plan changed since the approval; a repeat answers the shift already started.",
        arguments: object({ seat: { type: "string", enum: enumOf(startValues), description: "`host`, then `model <id>` and `effort <level>` when chosen; the shift runs on the agent's default connection." } }, ["seat"]),
      },
      isAvailable: () => board?.approved !== null && known,
      run: (args, _signal, onBehalf) => {
        const seat = startSeatOfChoice(textArgument(args.seat));
        if (seat.host === "") throw new Error("seat must name the agent the shift starts on");
        if (seat.connection !== undefined) throw new Error("a dispatch runs on the agent's default connection; name the seat without one");
        // A representative's dispatch names it, so the board weighs it against the delegations; the person's own needs none.
        const representative = onBehalf.representative;
        // The person's own call stands behind no agent; an agent's is weighed against the delegations.
        return change(
          {
            op: "dispatch",
            planRevision: needsPlan(),
            host: seat.host,
            ...(seat.model === undefined ? {} : { model: seat.model }),
            ...(seat.effort === undefined ? {} : { effort: seat.effort }),
            ...(representative === null ? {} : { representative }),
          },
          onBehalf.agent === null,
        );
      },
    }),
    [change, planRevision, board?.approved?.revision, startValues.join("|"), revision],
  );
};
