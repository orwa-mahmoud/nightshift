/** What an action's schema says of one value, in the keywords the actions use; any other is passed over. */
interface Shape {
  readonly type?: string | readonly string[];
  readonly enum?: readonly unknown[];
  readonly minimum?: number;
  readonly maximum?: number;
  readonly minLength?: number;
  readonly items?: Shape;
  readonly minItems?: number;
  readonly properties?: Readonly<Record<string, Shape>>;
  readonly required?: readonly string[];
  readonly additionalProperties?: unknown;
}

const isRecord = (value: unknown): value is Readonly<Record<string, unknown>> => typeof value === "object" && value !== null && !Array.isArray(value);

const TYPES: Readonly<Record<string, { readonly fits: (value: unknown) => boolean; readonly words: string }>> = {
  string: { fits: (value) => typeof value === "string", words: "text" },
  number: { fits: Number.isFinite, words: "a number" },
  integer: { fits: Number.isInteger, words: "a whole number" },
  boolean: { fits: (value) => typeof value === "boolean", words: "true or false" },
  array: { fits: Array.isArray, words: "a list" },
  object: { fits: isRecord, words: "an object" },
  null: { fits: (value) => value === null, words: "null" },
};

const typeProblem = (name: string, type: Shape["type"], value: unknown): string | undefined => {
  const kinds = [type ?? []].flat().flatMap((each) => TYPES[each] ?? []);
  return kinds.length === 0 || kinds.some((kind) => kind.fits(value)) ? undefined : `${name} must be ${kinds.map((kind) => kind.words).join(" or ")}`;
};

const numberProblem = (name: string, shape: Shape, value: number): string | undefined => {
  if (value < (shape.minimum ?? -Infinity)) return `${name} must be at least ${String(shape.minimum)}`;
  return value > (shape.maximum ?? Infinity) ? `${name} must be at most ${String(shape.maximum)}` : undefined;
};

const listProblem = (name: string, shape: Shape, value: readonly unknown[]): string | undefined => {
  if (value.length < (shape.minItems ?? 0)) return `${name} must hold at least ${String(shape.minItems)}`;
  const { items } = shape;
  return items === undefined ? undefined : firstOf(value.entries(), ([at, each]) => valueProblem(`${name}[${String(at)}]`, items, each));
};

const fieldsProblem = (within: string, shape: Shape, fields: Readonly<Record<string, unknown>>): string | undefined => {
  const missing = shape.required?.find((name) => fields[name] === undefined);
  if (missing !== undefined) return `${within}${missing} is required`;
  return firstOf(Object.entries(fields), ([name, value]) => {
    const field = shape.properties?.[name];
    if (field !== undefined) return valueProblem(`${within}${name}`, field, value);
    return shape.additionalProperties === false ? `${within}${name} is not an argument of this action` : undefined;
  });
};

const valueProblem = (name: string, shape: Shape, value: unknown): string | undefined => {
  const wrong = typeProblem(name, shape.type, value);
  if (wrong !== undefined) return wrong;
  if (shape.enum !== undefined && !shape.enum.includes(value)) return `${name} must be one of ${shape.enum.map(String).join(", ")}`;
  if (typeof value === "string") return value.length < (shape.minLength ?? 0) ? `${name} must not be empty` : undefined;
  if (typeof value === "number") return numberProblem(name, shape, value);
  if (Array.isArray(value)) return listProblem(name, shape, value);
  return isRecord(value) ? fieldsProblem(`${name}.`, shape, value) : undefined;
};

const firstOf = <T>(all: Iterable<T>, problem: (each: T) => string | undefined): string | undefined => {
  for (const each of all) {
    const found = problem(each);
    if (found !== undefined) return found;
  }
  return undefined;
};

/** What is wrong with a call's arguments for its action's schema, naming the first one that does not fit, or undefined when they all do. */
export const argumentProblem = (schema: Shape, args: Readonly<Record<string, unknown>>): string | undefined => fieldsProblem("", schema, args);
