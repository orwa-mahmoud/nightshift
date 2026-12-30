import type {
  CouncilAction,
  CouncilContext,
  CouncilEntry,
  CouncilMessageRequest,
  CouncilParticipant,
  CouncilSettingsChange,
  ParticipantChange,
  ParticipantRequest,
} from "@contracts/council";
import { COUNCIL_ACTIONS, COUNCIL_CONTEXTS, COUNCIL_ENTRY_KINDS, PARTICIPANT_STATES } from "@contracts/council";
import { type Seat, seatOf } from "@contracts/agents";
import type { AskedSeat } from "@shared/agents/use-seat-asked";
import { isRecord, requiredTextArgument, textListArgument } from "@shared/catalog/arguments";

/** One seat as the owner fills it in before it joins: the picked agent, connection and model, its effort, and its optional label, groups and context. */
export interface SeatDraft {
  /** A model picker's value: `host`, `host/connection`, then `model <id>`; null before one is picked. */
  readonly choice: string | null;
  readonly effort: string | null;
  readonly label: string;
  readonly groups: readonly string[];
  /** What it alone is told; null follows the council. */
  readonly context: CouncilContext | null;
  /** The character it acts as; null leaves it to the project's or the person's choice. */
  readonly character: string | null;
}

export const EMPTY_SEAT: SeatDraft = { choice: null, effort: null, label: "", groups: [], context: null, character: null };

/** The request a filled-in seat joins with; null while no agent is picked. Only what the owner set is sent. */
export const participantRequestOf = (draft: SeatDraft): ParticipantRequest | null => {
  const seat = draft.choice === null ? null : seatOf(draft.choice);
  if (seat === null) return null;
  const label = draft.label.trim();
  return {
    host: seat.host,
    ...(seat.connection === undefined ? {} : { connection: seat.connection }),
    ...(seat.model === undefined ? {} : { model: seat.model }),
    ...(draft.effort === null ? {} : { effort: draft.effort }),
    ...(label === "" ? {} : { label }),
    ...(draft.groups.length === 0 ? {} : { groups: [...draft.groups] }),
    ...(draft.context === null ? {} : { context: draft.context }),
    ...(draft.character === null ? {} : { character: draft.character }),
  };
};

/** A recipient as the picker holds it: a participant by its id, or a group by its name, kept apart so a group may share a participant's name. */
const RECIPIENT_PREFIXES = { participant: "participant:", group: "group:" } as const;

export const participantRecipient = (id: string): string => `${RECIPIENT_PREFIXES.participant}${id}`;
export const groupRecipient = (name: string): string => `${RECIPIENT_PREFIXES.group}${name}`;

/** The recipients picked that are still in the council: a participant that left and a group nobody is in any more go. */
export const stillThere = (picked: readonly string[], participants: readonly CouncilParticipant[]): string[] => {
  const there = new Set([...participants.filter(isPresent).map((participant) => participantRecipient(participant.id)), ...groupsOf(participants).map(groupRecipient)]);
  return picked.filter((recipient) => there.has(recipient));
};

/** Whether a message to the recipients picked reaches somebody who edits the plan; nobody picked is everybody. */
export const reachesEditor = (picked: readonly string[], participants: readonly CouncilParticipant[]): boolean =>
  participants.some((participant) => participant.edits && isPresent(participant) && (picked.length === 0 || [participantRecipient(participant.id), ...participant.groups.map(groupRecipient)].some((recipient) => picked.includes(recipient))));

/** The `to` a message names for the recipients picked: participants by id and groups by name. */
export const recipientsOf = (picked: readonly string[]): string[] =>
  picked.map((value) => {
    if (value.startsWith(RECIPIENT_PREFIXES.participant)) return value.slice(RECIPIENT_PREFIXES.participant.length);
    if (value.startsWith(RECIPIENT_PREFIXES.group)) return value.slice(RECIPIENT_PREFIXES.group.length);
    throw new Error(`the recipient ${value} is neither a participant nor a group`);
  });

/**
 * A message to the council. Picked recipients are sent as `to`; with none picked, `to` is left
 * out, so the `@names` in the text decide, and a text that names nobody reaches everyone.
 */
export const messageRequestOf = (text: string, action: CouncilAction, picked: readonly string[]): CouncilMessageRequest => ({
  text,
  action,
  ...(picked.length === 0 ? {} : { to: recipientsOf(picked) }),
});

/** Every group a participant still in the council belongs to, once each, in the order they first appear. */
export const groupsOf = (participants: readonly CouncilParticipant[]): string[] => [
  ...new Set(participants.filter((participant) => participant.state !== PARTICIPANT_STATES.left).flatMap((participant) => participant.groups)),
];

export const isPresent = (participant: CouncilParticipant): boolean => participant.state !== PARTICIPANT_STATES.left;

/** One question with what came of it, up to the next one; what came before any question has none. */
export interface Round {
  readonly asked: Extract<CouncilEntry, { kind: typeof COUNCIL_ENTRY_KINDS.asked }> | null;
  readonly rest: readonly CouncilEntry[];
}

/** The council's record by question, in order. */
export const roundsOf = (entries: readonly CouncilEntry[]): Round[] =>
  entries.reduce<Round[]>((rounds, entry) => {
    if (entry.kind === COUNCIL_ENTRY_KINDS.asked) return [...rounds, { asked: entry, rest: [] }];
    const last = rounds.at(-1) ?? { asked: null, rest: [] };
    return [...rounds.slice(0, -1), { ...last, rest: [...last.rest, entry] }];
  }, []);

/** The participants still in the council in the order they take turns: the custom order first, then the rest in the council's own order. */
export const inTurnOrder = (participants: readonly CouncilParticipant[], turns: readonly string[]): CouncilParticipant[] => {
  const present = participants.filter(isPresent);
  const placed = turns.flatMap((id) => present.filter((participant) => participant.id === id));
  return [...placed, ...present.filter((participant) => !turns.includes(participant.id))];
};

/** Who a council entry names, as the owner reads it: the participant's label, else the name as given. */
export const nameIn = (participants: readonly CouncilParticipant[], id: string): string => participants.find((participant) => participant.id === id)?.label ?? id;

/** Whether the entry's author is a participant; anyone else who asks or decides is the owner at the app. */
export const isParticipant = (participants: readonly CouncilParticipant[], id: string): boolean => participants.some((participant) => participant.id === id);

// What the assistant's calls carry, read loudly: a wrong shape says which argument and why.

export const optionalTexts = (args: Readonly<Record<string, unknown>>, name: string): string[] | undefined => (args[name] === undefined ? undefined : textListArgument(args[name], name));

const isContext = (value: unknown): value is CouncilContext => Object.values<unknown>(COUNCIL_CONTEXTS).includes(value);

export const actionOf = (value: unknown): CouncilAction => {
  if (value === undefined) return COUNCIL_ACTIONS.ask;
  const found = Object.values(COUNCIL_ACTIONS).find((action) => action === value);
  if (found === undefined) throw new Error(`action must be one of ${Object.values(COUNCIL_ACTIONS).join(", ")}`);
  return found;
};

/** One participant from an assistant's call; the server checks the rest of what it names. */
export const participantArgument = (value: unknown, name: string): ParticipantRequest => {
  if (!isRecord(value) || typeof value.host !== "string" || value.host === "") throw new Error(`${name} must name its host`);
  if (value.context !== undefined && !isContext(value.context)) throw new Error(`${name}.context must be one of ${Object.values(COUNCIL_CONTEXTS).join(", ")}`);
  const text = (key: string) => {
    const field = value[key];
    if (field === undefined) return {};
    if (typeof field !== "string") throw new Error(`${name}.${key} must be text`);
    return { [key]: field };
  };
  return {
    host: value.host,
    ...text("connection"),
    ...text("model"),
    ...text("effort"),
    ...text("label"),
    ...text("character"),
    ...(value.groups === undefined ? {} : { groups: textListArgument(value.groups, `${name}.groups`) }),
    ...(value.context === undefined ? {} : { context: value.context }),
  };
};

export const participantsArgument = (value: unknown): ParticipantRequest[] => {
  if (!Array.isArray(value) || value.length === 0) throw new Error("participants must be a list of at least one participant");
  return value.map((entry, index) => participantArgument(entry, `participants[${String(index)}]`));
};

/** A participant a call asks for on the seat its agent takes, and what to tell the one who asked about a model its agent does not list. */
export const seatedAs = ({ effort, ...rest }: ParticipantRequest, check: (seat: Seat) => AskedSeat): { readonly participant: ParticipantRequest; readonly note: string | null } => {
  const { seat, note } = check({ ...rest, ...(effort === undefined ? {} : { effort }) });
  return { participant: { ...rest, ...seat }, note };
};

/** Who is in the council as a call may name them, each id with its label. */
export const whoIsIn = (participants: readonly CouncilParticipant[]): string => participants.filter(isPresent).map((participant) => `${participant.id} is ${participant.label}`).join(", ");

/** The participant a call names by its id; one that is not in the council is refused with those that are. */
export const participantIdArgument = (args: Readonly<Record<string, unknown>>, participants: readonly CouncilParticipant[]): string => {
  const id = requiredTextArgument(args, "participant");
  if (!participants.some((participant) => participant.id === id && isPresent(participant))) throw new Error(`participant must be the id of one in this council: ${whoIsIn(participants)}`);
  return id;
};

/** A change to the settings from an assistant's call, passed on whole: the server names a field it refuses. */
export const settingsArgument = (value: unknown, name: string): CouncilSettingsChange => {
  if (!isRecord(value)) throw new Error(`${name} must be an object of settings`);
  return value;
};

export const participantChangeArgument = (args: Readonly<Record<string, unknown>>): ParticipantChange => {
  const label = args.label;
  if (label !== undefined && typeof label !== "string") throw new Error("label must be text");
  const context = args.context;
  if (context !== undefined && context !== null && !isContext(context)) throw new Error(`context must be one of ${Object.values(COUNCIL_CONTEXTS).join(", ")}, or null to follow the council`);
  const groups = optionalTexts(args, "groups");
  return {
    ...(label === undefined ? {} : { label }),
    ...(groups === undefined ? {} : { groups }),
    ...(context === undefined ? {} : { context }),
  };
};

/** A picker's value as one of an enum's values; null for no value or one the enum does not hold. */
export const oneOf = <T extends string>(values: readonly T[], value: string | null): T | null => values.find((candidate) => candidate === value) ?? null;
