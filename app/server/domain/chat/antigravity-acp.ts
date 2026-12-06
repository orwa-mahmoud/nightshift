import type { ChatEvent } from "../../../contracts/chat.js";
import { SESSION_STATES } from "../../../contracts/chat.js";

/** One JSON value the Agent Client Protocol uses as an object. */
type Json = Readonly<Record<string, unknown>>;

const record = (value: unknown): Json | undefined =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Json) : undefined;

/** What the person decided, in the shape the permission tool returns. */
export interface PersonAnswer {
  readonly behavior: "allow" | "deny";
  readonly message?: string;
  readonly updatedInput?: unknown;
}

export interface AcpOption {
  readonly optionId: string;
  readonly kind: string;
}

/** The `result` of a `session/request_permission` response. */
export type PermissionBody =
  | { readonly outcome: { readonly outcome: "selected"; readonly optionId: string } }
  | { readonly outcome: { readonly outcome: "cancelled" } };

/** One question the agent's elicitation form puts to the person. */
export interface ElicitationQuestion {
  readonly key: string;
  /** Present when the form has a free-text field beside the choices. */
  readonly otherKey?: string;
  readonly question: string;
  readonly choices: readonly { readonly label: string; readonly value: string }[];
}

/** The `result` of an `elicitation/create` response. */
export type ElicitationBody = { readonly action: "accept"; readonly content: Readonly<Record<string, string>> } | { readonly action: "decline" };

export interface ParsedAcpLine {
  readonly events: readonly ChatEvent[];
  /** True when the line is the agent's reply to `session/prompt` and the turn is over. */
  readonly turnEnded: boolean;
}

const EMPTY: ParsedAcpLine = { events: [], turnEnded: false };

const textBlocks = (content: unknown): string => {
  if (!Array.isArray(content)) return "";
  return content
    .map((item) => {
      const block = record(item);
      return block?.["type"] === "text" && typeof block["text"] === "string" ? block["text"] : "";
    })
    .join("");
};

const toolCall = (update: Json): { id: string; name: string; input: unknown } | undefined => {
  const id = update["toolCallId"];
  const name = update["name"];
  if (typeof id !== "string" || typeof name !== "string" || name === "") return undefined;
  return { id, name, input: update["rawInput"] !== undefined ? update["rawInput"] : update["args"] };
};

const eventsFromUpdate = (update: Json | undefined): ChatEvent[] => {
  if (update === undefined) return [];
  if (update["sessionUpdate"] === "agent_message_chunk") {
    const content = record(update["content"]);
    if (content?.["type"] === "text" && typeof content["text"] === "string" && content["text"] !== "") {
      return [{ kind: "text-delta", text: content["text"] }];
    }
    return [];
  }
  const call = toolCall(update);
  if (call === undefined) return [];
  if (update["sessionUpdate"] === "tool_call") return [{ kind: "tool-call", id: call.id, name: call.name, input: call.input }];
  if (update["sessionUpdate"] !== "tool_call_update") return [];
  const status = update["status"];
  if (status !== "completed" && status !== "failed" && status !== "error" && status !== "cancelled") return [];
  return [
    {
      kind: "tool-result",
      id: call.id,
      isError: status !== "completed",
      text: textBlocks(update["content"]) || status,
    },
  ];
};

/**
 * Reads one line of `agy acp`. Session updates become the screen's events. A prompt's
 * `stopReason` ends the turn. Permission requests and questions are not events here: the
 * connector answers those itself. A line that is not JSON is an error, never dropped.
 */
export const parseAntigravityLine = (line: string): ParsedAcpLine => {
  if (line.trim() === "") return EMPTY;
  let parsed: unknown;
  try {
    parsed = JSON.parse(line);
  } catch {
    return { events: [{ kind: "error", message: `the agent printed a line that is not JSON: ${line.slice(0, 200)}` }], turnEnded: false };
  }
  const data = record(parsed);
  if (data === undefined) return EMPTY;
  if (data["method"] === "session/update") return { events: eventsFromUpdate(record(record(data["params"])?.["update"])), turnEnded: false };
  const stopReason = record(data["result"])?.["stopReason"];
  if (typeof stopReason !== "string") return EMPTY;
  const isError = stopReason === "refusal" || stopReason === "cancelled";
  return {
    events: [
      { kind: "turn-end", isError, text: "" },
      { kind: "state", state: SESSION_STATES.idle },
    ],
    turnEnded: true,
  };
};

/** The options on a `session/request_permission` request. Anything that is not an option is skipped. */
export const acpOptions = (params: unknown): AcpOption[] => {
  const options = record(params)?.["options"];
  if (!Array.isArray(options)) return [];
  const parsed: AcpOption[] = [];
  for (const item of options) {
    const option = record(item);
    if (option !== undefined && typeof option["optionId"] === "string" && typeof option["kind"] === "string") {
      parsed.push({ optionId: option["optionId"], kind: option["kind"] });
    }
  }
  return parsed;
};

/** The tool a permission request is about: its name and the arguments the person should see. */
export const permissionTool = (params: unknown): { readonly name: string; readonly input: unknown } => {
  const toolCallRecord = record(record(params)?.["toolCall"]);
  const name = toolCallRecord?.["name"];
  const input = toolCallRecord?.["rawInput"] !== undefined ? toolCallRecord["rawInput"] : toolCallRecord?.["args"];
  return { name: typeof name === "string" && name !== "" ? name : "tool", input: input ?? {} };
};

const choicesOf = (property: Json): { label: string; value: string }[] => {
  const oneOf = property["oneOf"];
  if (!Array.isArray(oneOf)) return [];
  const choices: { label: string; value: string }[] = [];
  for (const item of oneOf) {
    const choice = record(item);
    if (choice !== undefined && typeof choice["title"] === "string" && typeof choice["const"] === "string") {
      choices.push({ label: choice["title"], value: choice["const"] });
    }
  }
  return choices;
};

/** The questions in an `elicitation/create` form. Free-text companions (`q1_other`) stay attached, not asked twice. */
export const elicitationQuestions = (params: unknown): ElicitationQuestion[] => {
  const properties = record(record(record(params)?.["requestedSchema"])?.["properties"]);
  if (properties === undefined) return [];
  const questions: ElicitationQuestion[] = [];
  for (const [key, value] of Object.entries(properties)) {
    if (key.endsWith("_other")) continue;
    const property = record(value);
    if (property === undefined || typeof property["title"] !== "string" || property["title"] === "") continue;
    const choices = choicesOf(property);
    if (choices.length === 0) continue;
    const otherKey = `${key}_other`;
    questions.push({
      key,
      question: property["title"],
      choices,
      ...(record(properties[otherKey]) !== undefined ? { otherKey } : {}),
    });
  }
  return questions;
};

const answersOf = (answer: PersonAnswer): Readonly<Record<string, string>> | undefined => {
  const answers = record(record(answer.updatedInput)?.["answers"]);
  if (answers === undefined) return undefined;
  const parsed: Record<string, string> = {};
  for (const [key, value] of Object.entries(answers)) if (typeof value === "string") parsed[key] = value;
  return parsed;
};

/**
 * Turns the person's choice into the form result. A listed choice is sent as the option's
 * `const` (the title is only what the person saw). Anything else goes to the free-text field.
 */
export const elicitationBody = (params: unknown, answer: PersonAnswer): ElicitationBody => {
  if (answer.behavior === "deny") return { action: "decline" };
  const answers = answersOf(answer);
  if (answers === undefined) return { action: "decline" };
  const content: Record<string, string> = {};
  for (const question of elicitationQuestions(params)) {
    const chosen = answers[question.question];
    if (chosen === undefined) continue;
    const match = question.choices.find((choice) => choice.label === chosen);
    if (match !== undefined) content[question.key] = match.value;
    else if (question.otherKey !== undefined) content[question.otherKey] = chosen;
  }
  return Object.keys(content).length === 0 ? { action: "decline" } : { action: "accept", content };
};

/** Prefers a one-turn grant or refusal over a permanent rule. Cancels when the form offers neither. */
export const permissionBody = (answer: PersonAnswer, options: readonly AcpOption[]): PermissionBody => {
  const preferred = answer.behavior === "allow" ? ["allow_once", "allow_always"] : ["reject_once", "reject_always"];
  for (const kind of preferred) {
    const match = options.find((option) => option.kind === kind);
    if (match !== undefined) return { outcome: { outcome: "selected", optionId: match.optionId } };
  }
  const prefix = answer.behavior === "allow" ? "allow" : "reject";
  const fallback = options.find((option) => option.kind.startsWith(prefix));
  return fallback === undefined ? { outcome: { outcome: "cancelled" } } : { outcome: { outcome: "selected", optionId: fallback.optionId } };
};
