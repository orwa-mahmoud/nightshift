import { CHARACTER_PATHS, type CharactersResponse } from "@contracts/characters";
import type { Assignment, NamedCharacter, Seat } from "@contracts/plans";
import { NO_CHARACTER } from "@contracts/plans";
import { getJson } from "@shared/api/client";
import { isRecord } from "@shared/catalog/arguments";
import { onSeat, seatSaid } from "./assignments/said";
import { seatOfChoice } from "./api";

// What a call says of an agent of a plan, read the same way by every action that names one.

export const SEAT_FORM = "host model <model> effort <level>, such as cursor model grok-4.7 effort high";
const SEAT_WORDS = /^\S+(?: model \S+)?(?: effort \S+)?$/;

const SKILL = { type: "object", properties: { source: { type: "string" }, key: { type: "string" }, on: { type: "boolean" } }, required: ["source", "key", "on"], additionalProperties: false } as const;

/** An agent of a plan as a call names it: text changes only the agent it runs on, an object says the whole line. */
export const ASSIGNMENT_SCHEMA = {
  type: ["string", "object", "null"],
  description: `Text, ${SEAT_FORM}: changes the agent alone and keeps its character and skills. An object says the whole line: host, model and effort; character, one of the person's by its id, or ${NO_CHARACTER}; skills switched on or off for this assignment only. What it leaves out is for the plan, the project or the character to say: with no model, the character's preferred one is used on the agent it is for. Null or empty clears the line.`,
  properties: { host: { type: "string" }, model: { type: "string" }, effort: { type: "string" }, character: { type: ["string", "object"] }, skills: { type: "array", items: SKILL } },
} as const;

export const seatGiven = (value: string): Seat => {
  if (!SEAT_WORDS.test(value.trim())) throw new Error(`${value} cannot be read; write it as: ${SEAT_FORM}`);
  return seatOfChoice(value);
};

/** The character a call names by its id; the plan keeps its name beside it, for the person who reads the line. */
const characterGiven = async (value: unknown): Promise<NamedCharacter | typeof NO_CHARACTER> => {
  if (value === NO_CHARACTER) return NO_CHARACTER;
  const id = isRecord(value) ? value.id : value;
  if (isRecord(value) && typeof value.id === "string" && typeof value.name === "string") return { id: value.id, name: value.name };
  const { characters } = await getJson<CharactersResponse>(CHARACTER_PATHS.characters);
  const found = characters.find((character) => character.id === id);
  if (found === undefined) throw new Error(`no character has the id ${String(id)}; the characters are ${JSON.stringify(characters.filter((each) => !each.retired).map(({ id: one, name }) => ({ id: one, name })))}`);
  return { id: found.id, name: found.name };
};

const sameSeat = (left: Seat, right: Seat | null): boolean => right !== null && left.host === right.host && left.model === right.model && left.effort === right.effort;

/** What a line says after a call's argument, over what it says `now`. `placed` writes a seat as its agent takes it; one the line has already stays as it is. */
export const assignmentGiven = async (value: unknown, now: Assignment | null, placed: (seat: Seat) => Seat): Promise<Assignment | null> => {
  const had = seatSaid(now);
  const seatFor = (asked: Seat): Seat => {
    if (sameSeat(asked, had)) return asked;
    // A model named with no effort keeps the effort it had.
    return asked.effort === undefined && had !== null && had.host === asked.host && had.model === asked.model ? had : placed(asked);
  };
  if (typeof value === "string") return value.trim() === "" ? null : onSeat(now, seatFor(seatGiven(value)));
  if (!isRecord(value)) return null;
  // Words nobody can read stay as they are written.
  if (isRecord(value.unread)) return value;
  const { character, skills } = value as { readonly character?: unknown; readonly skills?: Assignment["skills"] };
  const asked = seatSaid(value);
  let taken: Seat | null = null;
  if (asked !== null) taken = sameSeat(asked, had) ? asked : placed(asked);
  return onSeat({ ...(character === undefined ? {} : { character: await characterGiven(character) }), ...(skills === undefined ? {} : { skills }) }, taken);
};

/** The entries of a list a call names, each on its own; text holds several, joined by `;`. */
export const assignmentsGiven = async (value: unknown, now: readonly Assignment[], placed: (seat: Seat) => Seat): Promise<readonly Assignment[]> => {
  const listed: readonly unknown[] = Array.isArray(value) ? value : [];
  const entries: readonly unknown[] = typeof value === "string" ? value.split(";").map((each) => each.trim()) : listed;
  const said = await Promise.all(
    entries.map((each) => {
      const fromText = typeof each === "string" && each !== "" ? seatGiven(each) : null;
      const asked = fromText ?? (isRecord(each) ? seatSaid(each) : null);
      const had = asked === null ? undefined : now.find((one) => { const seat = seatSaid(one); return seat !== null && seat.host === asked.host && seat.model === asked.model; });
      return assignmentGiven(each, had ?? null, placed);
    }),
  );
  return said.filter((each) => each !== null);
};
