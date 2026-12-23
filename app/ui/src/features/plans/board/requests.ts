import type { BoardChange, BoardDetail, Proposal, ProposalResponse, ProposalScope, ProposalStage, ProposalState, RouteMode } from "@contracts/board";
import { BOARD_EDIT_MARKERS, PROPOSAL_SCOPES, PROPOSAL_STAGES, PROPOSAL_STATES, ROUTE_MODES } from "@contracts/board";
import type { CouncilParticipant } from "@contracts/council";
import { REQUESTER } from "@contracts/delegation";
import { nameIn } from "../council/requests";

/** A change as a screen or the assistant makes it; the board revision it was made from is added when it is sent. */
type Unrevised<Change> = Change extends unknown ? Omit<Change, "boardRevision"> : never;
export type BoardEdit = Unrevised<BoardChange>;

export const STAGES: readonly ProposalStage[] = Object.values(PROPOSAL_STAGES);

/** The proposals still on the board, in the person's order: open ones and those kept for later. */
export const onBoard = (board: BoardDetail): Proposal[] =>
  board.proposals.filter((proposal) => proposal.state === PROPOSAL_STATES.open || proposal.state === PROPOSAL_STATES.later).sort((a, b) => a.position - b.position);

/** The proposals apart from the board: accepted into the plan, or set aside unaccepted. */
export const offBoard = (board: BoardDetail): Proposal[] =>
  board.proposals.filter((proposal) => proposal.state === PROPOSAL_STATES.accepted || proposal.state === PROPOSAL_STATES.setAside).sort((a, b) => a.position - b.position);

export const latestRevision = (proposal: Proposal) => proposal.revisions.at(-1) ?? null;

/** The stages a proposal goes through: its own, or the board's. */
export const stagesOf = (board: BoardDetail, proposal: Proposal): readonly ProposalStage[] => proposal.workflow ?? board.workflow;

export const responsesTo = (proposal: Proposal, revision: number): ProposalResponse[] => proposal.responses.filter((response) => response.revision === revision);

/** Each participant's latest answer to the proposal's latest revision. */
export const latestAnswers = (proposal: Proposal): ProposalResponse[] => {
  const latest = latestRevision(proposal);
  return latest === null ? [] : [...new Map(responsesTo(proposal, latest.number).map((response) => [response.participant, response])).values()];
};

/** Whether the answers to a revision part ways: one holds it as it stands and another does not, or anyone does not. */
export const disagrees = (responses: readonly ProposalResponse[]): boolean => responses.some((response) => response.agrees === false);

/** The stage a proposal goes to next by its workflow; the first stage when it has none yet or is at the end. */
export const nextStage = (stages: readonly ProposalStage[], current: ProposalStage | null): ProposalStage | null => {
  if (stages.length === 0) return null;
  const at = current === null ? -1 : stages.indexOf(current);
  return stages[at + 1] ?? stages[0] ?? null;
};

/** Whether a proposal of this scope is written as edits to the plan, rather than as a new item. */
export const writtenAsEdits = (scope: ProposalScope): boolean => scope !== PROPOSAL_SCOPES.idea;

/** A text with one more empty find-and-replace block at its end, for the person to fill in. */
export const withEditBlock = (text: string): string => {
  const block = [BOARD_EDIT_MARKERS.find, "", BOARD_EDIT_MARKERS.replace, "", BOARD_EDIT_MARKERS.end].join("\n");
  return text.trim() === "" ? block : `${text.trimEnd()}\n\n${block}`;
};

/** Who wrote or put something on the board, as the person reads it: `you` for the person, a participant's label, else the name as given, such as a representative's. */
export const authorIn = (participants: readonly CouncilParticipant[], id: string, you: string): string => (id === REQUESTER ? you : nameIn(participants, id));

// What the assistant's calls carry, read loudly: a wrong value says which argument and why.

const member = <T extends string>(values: readonly T[], value: unknown, name: string): T => {
  const found = values.find((candidate) => candidate === value);
  if (found === undefined) throw new Error(`${name} must be one of ${values.join(", ")}`);
  return found;
};

export const stageArgument = (value: unknown, name: string): ProposalStage => member(STAGES, value, name);
export const scopeArgument = (value: unknown): ProposalScope => member(Object.values(PROPOSAL_SCOPES), value, "scope");
export const stateArgument = (value: unknown): ProposalState => member(Object.values(PROPOSAL_STATES), value, "state");
export const modeArgument = (value: unknown): RouteMode => member(Object.values(ROUTE_MODES), value, "mode");

/** A workflow from an assistant's call: a list of stages, or null for a proposal to follow the board's. */
export const stagesArgument = (value: unknown): ProposalStage[] | null => {
  if (value === null) return null;
  if (!Array.isArray(value)) throw new Error("stages must be a list of stages, or null to follow the board's");
  return value.map((stage, index) => stageArgument(stage, `stages[${String(index)}]`));
};
