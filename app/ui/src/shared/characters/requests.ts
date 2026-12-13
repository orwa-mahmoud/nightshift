import type { CharacterChange, CharacterChoice, CharacterScope, CharacterSeat } from "@contracts/characters";
import { CHARACTER_EXAMPLES, CHARACTER_SCOPES } from "@contracts/characters";

// What the assistant's calls carry, read loudly: a wrong shape says which argument and why.

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

const textOrNull = (value: unknown, name: string): string | null => {
  if (value === null || value === undefined) return null;
  if (typeof value !== "string") throw new Error(`${name} must be text or null`);
  return value;
};

const seatArgument = (value: unknown, name: string): CharacterSeat => {
  if (!isRecord(value) || typeof value.host !== "string" || value.host === "") throw new Error(`${name} must name its host`);
  return { host: value.host, connection: textOrNull(value.connection, `${name}.connection`), model: textOrNull(value.model, `${name}.model`), effort: textOrNull(value.effort, `${name}.effort`) };
};

/** A text argument that must be there and not be empty. */
export const requiredText = (args: Readonly<Record<string, unknown>>, name: string): string => {
  const value = args[name];
  if (typeof value !== "string" || value.trim() === "") throw new Error(`${name} must be non-empty text`);
  return value;
};

const TEXT_FIELDS = ["name", "description", "instructions", "style", "avatar"] as const;

/** A new character or a change to one from an assistant's call: only the fields it names. */
export const characterChangeArgument = (args: Readonly<Record<string, unknown>>): CharacterChange => {
  const change: Record<string, unknown> = {};
  for (const field of TEXT_FIELDS) {
    const value = args[field];
    if (value === undefined) continue;
    if (typeof value !== "string") throw new Error(`${field} must be text`);
    change[field] = value;
  }
  const specialties = args.specialties;
  if (specialties !== undefined) {
    if (!Array.isArray(specialties) || !specialties.every((entry) => typeof entry === "string")) throw new Error("specialties must be a list of text");
    change.specialties = specialties;
  }
  const seats = args.preferredSeats;
  if (seats !== undefined) {
    if (!Array.isArray(seats)) throw new Error("preferredSeats must be a list of seats");
    change.preferredSeats = seats.map((seat, index) => seatArgument(seat, `preferredSeats[${String(index)}]`));
  }
  if (args.example !== undefined) {
    const example = textOrNull(args.example, "example");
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
  const character = textOrNull(args.character, "character");
  const target = textOrNull(args.target, "target");
  const council = textOrNull(args.council, "council");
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
  description: { type: "string" },
  instructions: { type: "string", description: "How the agent is told to work when it acts as this character." },
  specialties: { type: "array", items: { type: "string" } },
  style: { type: "string" },
  avatar: { type: "string", description: "A short mark shown beside its name: an emoji or one or two letters." },
  preferredSeats: { type: "array", items: SEAT_SCHEMA, description: "Seats it prefers, as suggestions the person applies; choosing the character never moves a conversation." },
} as const;
