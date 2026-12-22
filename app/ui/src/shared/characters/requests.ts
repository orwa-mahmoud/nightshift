import type { CharacterChange, CharacterChoice, CharacterScope, CharacterSeat, CharacterSkill } from "@contracts/characters";
import { CHARACTER_EXAMPLES, CHARACTER_SCOPES } from "@contracts/characters";
import { fitsMark } from "@core/text-mark";
import { isRecord, nullableTextArgument } from "@shared/catalog/arguments";

// What the assistant's calls carry, read loudly: a wrong shape says which argument and why.

const seatArgument = (value: unknown, name: string): CharacterSeat => {
  if (!isRecord(value) || typeof value.host !== "string" || value.host === "") throw new Error(`${name} must name its host`);
  return { host: value.host, connection: nullableTextArgument(value.connection, `${name}.connection`), model: nullableTextArgument(value.model, `${name}.model`), effort: nullableTextArgument(value.effort, `${name}.effort`) };
};

const skillArgument = (value: unknown, name: string): CharacterSkill => {
  if (!isRecord(value) || typeof value.source !== "string" || value.source === "" || typeof value.key !== "string" || value.key === "") throw new Error(`${name} must name its source and key`);
  if (typeof value.enabled !== "boolean") throw new Error(`${name}.enabled must be true or false`);
  return { source: value.source, key: value.key, enabled: value.enabled };
};

const TEXT_FIELDS = ["name", "instructions", "avatar"] as const;

/** A new character or a change to one from an assistant's call: only the fields it names. */
export const characterChangeArgument = (args: Readonly<Record<string, unknown>>): CharacterChange => {
  const change: Record<string, unknown> = {};
  for (const field of TEXT_FIELDS) {
    const value = args[field];
    if (value === undefined) continue;
    if (typeof value !== "string") throw new Error(`${field} must be text`);
    change[field] = value;
  }
  if (typeof args.avatar === "string" && !fitsMark(args.avatar)) throw new Error("avatar must be one emoji or one or two letters");
  const skills = args.skills;
  if (skills !== undefined) {
    if (!Array.isArray(skills)) throw new Error("skills must be a list of skills");
    change.skills = skills.map((skill, index) => skillArgument(skill, `skills[${String(index)}]`));
  }
  const seats = args.preferredSeats;
  if (seats !== undefined) {
    if (!Array.isArray(seats)) throw new Error("preferredSeats must be a list of seats");
    change.preferredSeats = seats.map((seat, index) => seatArgument(seat, `preferredSeats[${String(index)}]`));
  }
  if (args.example !== undefined) {
    const example = nullableTextArgument(args.example, "example");
    if (example !== null && !Object.values<string>(CHARACTER_EXAMPLES).includes(example)) throw new Error(`example must be one of ${Object.values(CHARACTER_EXAMPLES).join(", ")}, or null`);
    change.example = example;
  }
  return change;
};

const isScope = (value: unknown): value is CharacterScope => Object.values<unknown>(CHARACTER_SCOPES).includes(value);

/** A choice of character from an assistant's call; `character` null clears the scope's choice. */
export const characterChoiceArgument = (args: Readonly<Record<string, unknown>>): CharacterChoice => {
  const scope = args.scope;
  if (!isScope(scope)) throw new Error(`scope must be one of ${Object.values(CHARACTER_SCOPES).join(", ")}`);
  const character = nullableTextArgument(args.character, "character");
  const target = nullableTextArgument(args.target, "target");
  const council = nullableTextArgument(args.council, "council");
  if (scope !== CHARACTER_SCOPES.person && target === null) throw new Error(`a ${scope} choice must name its target`);
  if (scope === CHARACTER_SCOPES.participant && council === null) throw new Error("a participant choice must name its council");
  return { scope, character, ...(target === null ? {} : { target }), ...(council === null ? {} : { council }) };
};

/** The seat a character's fields are described with to the assistant. */
export const SEAT_SCHEMA = {
  type: "object",
  properties: {
    host: { type: "string", description: "The agent, as the agents discovery names it." },
    connection: { type: ["string", "null"], description: "One of the agent's provider connections; null for its default one." },
    model: { type: ["string", "null"], description: "One of the connection's models; null for its default." },
    effort: { type: ["string", "null"] },
  },
  required: ["host"],
  additionalProperties: false,
} as const;

/** Every field a character has, for a new one or a change; only the fields named are set. */
export const characterFieldsSchema = {
  name: { type: "string", description: "What the character is called." },
  instructions: { type: "string", description: "How it thinks and works: the one text the agent is told when it acts as this character." },
  avatar: { type: "string", description: "A short mark shown beside its name: an emoji or one or two letters." },
  preferredSeats: { type: "array", items: SEAT_SCHEMA, description: "Seats it prefers, as suggestions the person applies; choosing the character never moves a conversation." },
  skills: {
    type: "array",
    description: "Every skill it has after the change, each by the source and key the skills listing gives it; one not enabled is kept but not offered to the agent.",
    items: { type: "object", properties: { source: { type: "string" }, key: { type: "string" }, enabled: { type: "boolean" } }, required: ["source", "key", "enabled"], additionalProperties: false },
  },
} as const;
