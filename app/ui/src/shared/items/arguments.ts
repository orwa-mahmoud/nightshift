import type { PlanItemParts, PlanItemRef } from "@contracts/plans";
import { textArgument } from "../catalog/arguments";

type Arguments = Readonly<Record<string, unknown>>;

/** The place in a list an action puts an item at. */
export const PLACE = { type: "integer", minimum: 1, description: "Its place, from 1." } as const;
/** A title an action gives an item. */
export const TITLE = { type: "string", description: "What it is, in a few words." } as const;
/** The argument an action takes for an item of a plan. */
export const ITEM = { type: ["string", "number"], description: "The item: its id, or its place in the list from 1." } as const;

/** The item an action's argument names, read loudly. */
export const refOf = (value: unknown): PlanItemRef => {
  if (typeof value === "number" || (typeof value === "string" && value !== "")) return value;
  throw new Error("item must be an item's id or its place");
};

export const REVISION = { type: "string", description: "The revision it was read at. Given, the change is refused when someone changed that part since, and the answer says what it says now." } as const;
/** One limit of a budget. */
const LIMIT_SCHEMA = {
  type: "object",
  properties: { seconds: { type: ["integer", "null"], minimum: 1, description: "Working time." }, tokens: { type: ["integer", "null"], minimum: 1 } },
  required: ["seconds", "tokens"],
  additionalProperties: false,
} as const;
export const PARTS = {
  what: { type: "string", description: "What to build, as Markdown bullets. What it waits for is a bullet of its own: - After item 2." },
  verify: { type: "string", description: "How it is checked before it counts as done: the commands or the look at the screen." },
  evidence: { type: "string", description: "What shows the work to a reader, such as a screenshot's name." },
  commit: { type: "string", description: "The commit's message." },
  touches: { type: "string", description: "The files it touches, as paths in the project with commas between them, such as src/app.ts, docs/. Items that share none can be worked at the same time." },
  budget: { type: "string", description: "The most it may use, in time, tokens or both: soft 30m, hard 45m / 2M tokens. At soft it is wrapped up, at hard it is stopped." },
  shows: {
    type: ["object", "null"],
    properties: { kinds: { type: "array", items: { type: "string" } }, words: { type: "string" } },
    required: ["kinds", "words"],
    additionalProperties: false,
    description: "The evidence by its parts, in place of evidence: keys of the evidence catalog, and words beside them. Null takes it off.",
  },
  limits: {
    type: ["object", "null"],
    properties: { soft: LIMIT_SCHEMA, hard: LIMIT_SCHEMA },
    required: ["soft", "hard"],
    additionalProperties: false,
    description: "The budget as numbers, in place of budget. Null takes it off.",
  },
  receipt: { type: "string", description: "The receipt it is written up with: a key of the receipts catalog. Empty for the one in use." },
  priority: { type: "string", description: "A key of the priorities catalog. Empty for none." },
} as const;

const WORD_PARTS = ["title", "what", "verify", "evidence", "commit", "touches", "budget", "receipt", "priority"] as const;
const MADE_PARTS = ["shows", "limits"] as const;

/** The parts a call names, each as an edit writes it: words, or the schema's own shape. */
export const partsOf = (args: Arguments): PlanItemParts => ({
  ...Object.fromEntries(WORD_PARTS.filter((name) => args[name] !== undefined).map((name) => [name, textArgument(args[name])])),
  ...Object.fromEntries(MADE_PARTS.filter((name) => args[name] !== undefined).map((name) => [name, args[name]])),
});

export const revisionOf = (args: Arguments) => (args.revision === undefined ? {} : { revision: textArgument(args.revision) });
