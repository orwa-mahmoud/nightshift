// What an action's arguments carry, read the same way by every action: loudly, naming the argument that is wrong.

import type { ArgumentSchema } from "@contracts/catalog";

/** An action's text argument; one left out reads as empty. */
export const textArgument = (value: unknown): string => (typeof value === "string" ? value : "");

/** The text of a value; null for one that is empty or no text. */
export const textOrNull = (value: unknown): string | null => (typeof value === "string" && value !== "" ? value : null);

/** An argument's choices: the values on screen, or one empty choice while there are none, since a schema's enum cannot be empty. */
export const enumOf = (values: readonly string[]): string[] => (values.length === 0 ? [""] : [...values]);

/** The argument an action takes for its project: any project's id, or only `only` when the screen is one project's. */
export const projectIdField = (only?: string) => ({ type: "string" as const, ...(only === undefined ? {} : { enum: [only] }), description: "The project's id." });

/** The arguments of an action, and those it cannot do without. */
export const objectSchema = (properties: ArgumentSchema["properties"], required: readonly string[]): ArgumentSchema => ({ type: "object", properties, required, additionalProperties: false });

/** Whether an argument is an object of named fields, the shape a call's nested argument takes. */
export const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

/** A thing an agent names by its id, with the title a person knows it by. */
export const titled = (id: string, title: string): string => (id === title ? id : `${id} (${title})`);

/** What a call that names what is not there is refused with: the ones there are, so the next call can name one. */
export const noneNamed = (one: string, said: string, there: readonly string[]): Error => {
  const known = there.length === 0 ? "none yet" : there.join(", ");
  return new Error(`there is no ${one} named ${said}; there are ${known}`);
};

/** A text argument that must be there and not be empty, read loudly. */
export const requiredTextArgument = (args: Readonly<Record<string, unknown>>, name: string): string => {
  const value = args[name];
  if (typeof value !== "string" || value.trim() === "") throw new Error(`${name} must be non-empty text`);
  return value;
};

/** A text argument that may be null or left out, which both read as null. */
export const nullableTextArgument = (value: unknown, name: string): string | null => {
  if (value === null || value === undefined) return null;
  if (typeof value !== "string") throw new Error(`${name} must be text or null`);
  return value;
};

/** A list-of-text argument, read loudly. */
export const textListArgument = (value: unknown, name: string): string[] => {
  if (!Array.isArray(value) || !value.every((entry) => typeof entry === "string")) throw new Error(`${name} must be a list of text`);
  return [...value];
};

/** A whole-number argument an action takes, read loudly. */
export const wholeNumberArgument = (args: Readonly<Record<string, unknown>>, name: string): number => {
  const value = args[name];
  if (typeof value !== "number" || !Number.isInteger(value)) throw new Error(`${name} must be a whole number`);
  return value;
};

/** A whole-number argument an action may leave out. */
export const optionalWholeNumberArgument = (args: Readonly<Record<string, unknown>>, name: string): number | undefined =>
  args[name] === undefined ? undefined : wholeNumberArgument(args, name);

/** The arguments of an action that names the open project and nothing else. */
export const projectArguments = (projectId: string) => ({ type: "object" as const, properties: { projectId: projectIdField(projectId) }, required: ["projectId"], additionalProperties: false as const });

/** A list of known paths from an assistant's call. */
export const pathsArgument = (value: unknown, known: readonly string[]): string[] => {
  if (!Array.isArray(value) || value.length === 0) throw new Error("paths must be a non-empty list of text");
  return value.map((entry: unknown, index) => {
    if (typeof entry !== "string" || !known.includes(entry)) throw new Error(`paths[${String(index)}] must be one of ${known.join(", ")}`);
    return entry;
  });
};
