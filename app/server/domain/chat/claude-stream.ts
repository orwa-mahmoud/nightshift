import type { ChatEvent } from "../../../contracts/chat.js";
import { SESSION_STATES } from "../../../contracts/chat.js";

/** What one line of Claude Code's stream-json output means for the screen. */
export interface ClaudeLine {
  /** The host's own session id, when the line names it; a resume needs it. */
  readonly hostSessionId?: string;
  readonly events: readonly ChatEvent[];
}

type Json = Readonly<Record<string, unknown>>;

const record = (value: unknown): Json | undefined =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Json) : undefined;

const textOf = (content: unknown): string => {
  if (typeof content === "string") return content;
  if (!Array.isArray(content)) return "";
  return content
    .map((block) => {
      const item = record(block);
      return item?.type === "text" && typeof item.text === "string" ? item.text : "";
    })
    .join("");
};

const contentOf = (data: Json): readonly unknown[] => {
  const content = record(data.message)?.content;
  return Array.isArray(content) ? (content as unknown[]) : [];
};

/** A subagent's line carries the id of the tool call that started it; the screen shows only the main thread. */
const fromSubagent = (data: Json): boolean => data.parent_tool_use_id != null;

const systemEvents = (data: Json): ChatEvent[] => (data.subtype === "init" ? [{ kind: "state", state: SESSION_STATES.working }] : []);

const streamEvents = (data: Json): ChatEvent[] => {
  const event = record(data.event);
  const delta = record(event?.delta);
  const text = event?.type === "content_block_delta" && delta?.type === "text_delta" ? delta.text : undefined;
  return typeof text === "string" && !fromSubagent(data) ? [{ kind: "text-delta", text }] : [];
};

const assistantEvents = (data: Json): ChatEvent[] => {
  if (fromSubagent(data)) return [];
  const content = contentOf(data);
  const events: ChatEvent[] = [];
  const text = textOf(content);
  if (text !== "") events.push({ kind: "message", role: "assistant", text });
  for (const item of content.map(record)) {
    if (item?.type === "tool_use" && typeof item.id === "string" && typeof item.name === "string") {
      events.push({ kind: "tool-call", id: item.id, name: item.name, input: item.input });
    }
  }
  return events;
};

const userEvents = (data: Json): ChatEvent[] => {
  if (fromSubagent(data)) return [];
  const events: ChatEvent[] = [];
  for (const item of contentOf(data).map(record)) {
    if (item?.type === "tool_result" && typeof item.tool_use_id === "string") {
      events.push({ kind: "tool-result", id: item.tool_use_id, isError: item.is_error === true, text: textOf(item.content) });
    }
  }
  return events;
};

const resultEvents = (data: Json): ChatEvent[] => [
  { kind: "turn-end", isError: data.is_error === true || data.subtype !== "success", text: typeof data.result === "string" ? data.result : "" },
  { kind: "state", state: SESSION_STATES.idle },
];

/** The events each kind of line gives; a kind not listed shows nothing. */
const LINE_EVENTS: Readonly<Record<string, (data: Json) => ChatEvent[]>> = {
  system: systemEvents,
  stream_event: streamEvents,
  assistant: assistantEvents,
  user: userEvents,
  result: resultEvents,
};

/**
 * Reads one line of `claude -p --output-format stream-json --include-partial-messages`. Lines it
 * does not show (rate limits, command lists, summaries) give no events; a line that is not JSON is
 * an error event, never dropped.
 */
export const parseClaudeLine = (line: string): ClaudeLine => {
  if (line.trim() === "") return { events: [] };
  let parsed: unknown;
  try {
    parsed = JSON.parse(line);
  } catch {
    return { events: [{ kind: "error", message: `the agent printed a line that is not JSON: ${line.slice(0, 200)}` }] };
  }
  const data = record(parsed);
  if (data === undefined) return { events: [] };
  const events = typeof data.type === "string" ? (LINE_EVENTS[data.type]?.(data) ?? []) : [];
  return typeof data.session_id === "string" ? { hostSessionId: data.session_id, events } : { events };
};

/** A message for Claude Code's stream-json input. */
export const claudeUserMessage = (text: string): string =>
  `${JSON.stringify({ type: "user", message: { role: "user", content: text } })}\n`;
