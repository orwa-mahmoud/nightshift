import type { CouncilDetail } from "@contracts/council";
import { COUNCIL_ACTIONS, COUNCIL_CONTEXTS, COUNCIL_ENTRY_KINDS } from "@contracts/council";
import type { ActionDescriptor } from "@contracts/catalog";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { noted, useSeatAsked } from "@shared/agents/use-seat-asked";
import { useAction } from "@shared/catalog/context";
import { useCharacters } from "@shared/characters/api";
import { actionOf, isPresent, optionalTexts, participantArgument, participantChangeArgument, participantIdArgument, seatedAs, settingsArgument, whoIsIn } from "./requests";
import { PARTICIPANT_SCHEMA, SETTINGS_SCHEMA } from "./schemas";
import { enumOf, requiredTextArgument, wholeNumberArgument } from "@shared/catalog/arguments";
import type { Changes } from "./use-council-changes";

/** The council's actions for the assistant, the same changes the screen's own controls make. */
export const useCouncilActions = (detail: CouncilDetail | undefined, changes: Changes) => {
  const participants = detail?.participants ?? [];
  const ids = participants.filter(isPresent).map((participant) => participant.id);
  const present = whoIsIn(participants);
  const askedSeat = useSeatAsked("chat");
  const characters = (useCharacters().data?.characters ?? []).filter((character) => !character.retired).map((character) => character.id);
  const questions = detail?.entries.flatMap((entry) => (entry.kind === COUNCIL_ENTRY_KINDS.asked ? [entry.question] : [])) ?? [];
  const id = detail?.council.id ?? "";
  const known = detail !== undefined;
  /** What each of these acts on, for the person who is asked about it. */
  const on: Pick<ActionDescriptor, "on"> = detail === undefined ? {} : { on: { projectId: detail.council.projectId, councilId: id } };
  const participantArg = { type: "string" as const, enum: enumOf(ids), description: `The participant's id: ${present}.` };
  const write = ACTION_KINDS.write;

  useAction(
    () => ({
      descriptor: {
        key: "council.message",
        kind: write,
        ...on,
        description: "Say something to the open council with one of the owner's actions: ask, challenge, verify independently, compare answers, or apply to the plan. Without `to`, the `@names` in the text decide (`@all`, a label, a group) and a text naming nobody reaches everyone.",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            text: { type: "string" },
            action: { type: "string", enum: Object.values(COUNCIL_ACTIONS) },
            to: { type: "array", items: { type: "string" }, description: "Participants or groups by id or label." },
          },
          required: ["text"],
          additionalProperties: false,
        },
      },
      isAvailable: () => known,
      run: (args) => changes.messageTo(requiredTextArgument(args, "text"), actionOf(args.action), optionalTexts(args, "to")),
    }),
    [id, known],
  );

  useAction(
    () => ({
      descriptor: {
        key: "council.join",
        kind: write,
        ...on,
        description: "Seat another participant in the open council while the discussion goes on.",
        arguments: NO_ARGUMENTS,
        jsonSchema: PARTICIPANT_SCHEMA,
      },
      isAvailable: () => known,
      run: async (args) => {
        const { participant, note } = seatedAs(participantArgument(args, "participant"), askedSeat);
        return { ...(await changes.join(participant)), ...noted([note]) };
      },
    }),
    [id, known, askedSeat],
  );

  useAction(
    () => ({
      descriptor: {
        key: "council.leave",
        kind: write,
        ...on,
        description: "Take a participant out of the open council; what it said stays in the record.",
        arguments: { type: "object", properties: { participant: participantArg }, required: ["participant"], additionalProperties: false },
      },
      isAvailable: () => ids.length > 0,
      run: (args) => changes.leave(requiredTextArgument(args, "participant")),
    }),
    [id, present],
  );

  useAction(
    () => ({
      descriptor: {
        key: "council.participant",
        kind: write,
        ...on,
        description: "Change one participant of the open council: its label, its groups, or what it is told (null follows the council).",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            participant: participantArg,
            label: { type: "string", description: "What `@` addresses it by; a label someone else has gets a number." },
            groups: { type: "array", items: { type: "string" }, description: "Every group it is in from now on: ones the council has, or names of new ones." },
            context: { type: ["string", "null"], enum: [...Object.values(COUNCIL_CONTEXTS), null] },
          },
          required: ["participant"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: (args) => changes.participant(participantIdArgument(args, participants), participantChangeArgument(args)),
    }),
    [id, present],
  );

  useAction(
    () => ({
      descriptor: {
        key: "council.character",
        kind: write,
        ...on,
        description: "Choose the character one participant of the open council acts as, for it alone; an empty character clears it so the project's or the person's choice applies. Its seat stays as it is.",
        arguments: {
          type: "object",
          properties: { participant: participantArg, character: { type: "string", ...(characters.length === 0 ? {} : { enum: [...characters, ""] }), description: "The character's id; empty clears the participant's own choice." } },
          required: ["participant", "character"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: (args) => changes.character(requiredTextArgument(args, "participant"), typeof args.character === "string" && args.character !== "" ? args.character : null),
    }),
    [id, present, characters.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "council.settings",
        kind: write,
        ...on,
        description: "Change the open council's settings; only the settings named change, and the council names a field it refuses.",
        arguments: NO_ARGUMENTS,
        jsonSchema: SETTINGS_SCHEMA,
      },
      isAvailable: () => known,
      run: (args) => changes.settings(settingsArgument(args, "the settings")),
    }),
    [id, known],
  );

  useAction(
    () => ({
      descriptor: {
        key: "council.decide",
        kind: write,
        ...on,
        description: "Record the owner's decision on one of the open council's questions, with every participant's position.",
        arguments: {
          type: "object",
          properties: { question: { type: "number", minimum: 1, description: `The question's number; asked so far: ${questions.join(", ")}.` }, text: { type: "string", description: "The decision, in the owner's words." } },
          required: ["question", "text"],
          additionalProperties: false,
        },
      },
      isAvailable: () => questions.length > 0,
      run: (args) => changes.decide(wholeNumberArgument(args, "question"), requiredTextArgument(args, "text")),
    }),
    [id, questions.join("|")],
  );

  useAction(
    () => ({
      descriptor: { key: "council.stop", kind: write, ...on, description: "Stop the round going on in the open council.", arguments: NO_ARGUMENTS },
      isAvailable: () => detail?.council.busy === true,
      run: () => changes.stop(),
    }),
    [id, detail?.council.busy],
  );
};
