import { COUNCIL_AUTONOMY, COUNCIL_CONTEXTS, COUNCIL_EDITING, COUNCIL_PACES, COUNCIL_VERIFYING } from "@contracts/council";

/** What a participant request and a settings change look like to the assistant, from the contract's own values. */
export const PARTICIPANT_SCHEMA = {
  type: "object",
  properties: {
    host: { type: "string", description: "The agent, as the agents discovery names it." },
    connection: { type: "string", description: "One of the agent's provider connections; left out, its default one." },
    model: { type: "string", description: "One of the connection's models; left out, its default." },
    effort: { type: "string", description: "One of the efforts the model takes; left out, its default." },
    label: { type: "string", description: "What the owner calls it, which `@` addresses; optional." },
    groups: { type: "array", items: { type: "string" }, description: "The groups it is in: one the council has, or a name of a new one." },
    context: { type: "string", enum: Object.values(COUNCIL_CONTEXTS) },
    character: { type: "string", description: "The id of the character it acts as; left out, the project's or the person's choice applies." },
  },
  required: ["host"],
  additionalProperties: false,
} as const;

export const SETTINGS_SCHEMA = {
  type: "object",
  description: "Only the settings named change.",
  properties: {
    context: { type: "string", enum: Object.values(COUNCIL_CONTEXTS) },
    independentFirst: { type: "boolean" },
    turns: { type: "array", items: { type: "string" }, description: "Participants, by id or label, in the order they take turns; empty is the council's own order." },
    pace: { type: "string", enum: Object.values(COUNCIL_PACES) },
    autonomy: { type: "string", enum: Object.values(COUNCIL_AUTONOMY) },
    ownerDecides: { type: "array", items: { type: "string" }, description: "The decisions that stay the owner's, in the owner's words." },
    editing: {
      type: "object",
      properties: { mode: { type: "string", enum: Object.values(COUNCIL_EDITING) }, editors: { type: "array", items: { type: "string" }, description: "Participants by id or label: who edits when the mode is one or named; empty otherwise." } },
      required: ["mode", "editors"],
    },
    verifying: {
      type: "object",
      properties: { mode: { type: "string", enum: Object.values(COUNCIL_VERIFYING) }, count: { type: "number", minimum: 0 }, verifiers: { type: "array", items: { type: "string" }, description: "Participants by id or label, when the mode is named; empty otherwise." } },
      required: ["mode", "count", "verifiers"],
    },
    warnAtTokens: { type: ["number", "null"], description: "Warn once a participant has used this many tokens; null warns never." },
    budgetTokens: { type: ["number", "null"], description: "Stop asking a participant once it has used this many tokens; null sets no budget." },
  },
  additionalProperties: false,
} as const;
