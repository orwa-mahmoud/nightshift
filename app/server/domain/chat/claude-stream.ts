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
      return item?.["type"] === "text" && typeof item["text"] === "string" ? item["text"] : "";
    })
    .join("");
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
  const hostSessionId = typeof data["session_id"] === "string" ? data["session_id"] : undefined;
  const withId = (events: readonly ChatEvent[]): ClaudeLine => (hostSessionId === undefined ? { events } : { hostSessionId, events });

  switch (data["type"]) {
    case "system": {
      if (data["subtype"] === "init") return withId([{ kind: "state", state: SESSION_STATES.working }]);
      return withId([]);
    }
    case "stream_event": {
      const event = record(data["event"]);
      const delta = record(event?.["delta"]);
      if (event?.["type"] === "content_block_delta" && delta?.["type"] === "text_delta" && typeof delta["text"] === "string" && data["parent_tool_use_id"] == null) {
        return withId([{ kind: "text-delta", text: delta["text"] }]);
      }
      return withId([]);
    }
    case "assistant": {
      if (data["parent_tool_use_id"] != null) return withId([]);
      const message = record(data["message"]);
      const content = Array.isArray(message?.["content"]) ? (message["content"] as unknown[]) : [];
      const events: ChatEvent[] = [];
      const text = textOf(content);
      if (text !== "") events.push({ kind: "message", role: "assistant", text });
      for (const block of content) {
        const item = record(block);
        if (item?.["type"] === "tool_use" && typeof item["id"] === "string" && typeof item["name"] === "string") {
          events.push({ kind: "tool-call", id: item["id"], name: item["name"], input: item["input"] });
        }
      }
      return withId(events);
    }
    case "user": {
      if (data["parent_tool_use_id"] != null) return withId([]);
      const message = record(data["message"]);
      const content = Array.isArray(message?.["content"]) ? (message["content"] as unknown[]) : [];
      const events: ChatEvent[] = [];
      for (const block of content) {
        const item = record(block);
        if (item?.["type"] === "tool_result" && typeof item["tool_use_id"] === "string") {
          events.push({ kind: "tool-result", id: item["tool_use_id"], isError: item["is_error"] === true, text: textOf(item["content"]) });
        }
      }
      return withId(events);
    }
    case "result": {
      const isError = data["is_error"] === true || data["subtype"] !== "success";
      const text = typeof data["result"] === "string" ? data["result"] : "";
      return withId([
        { kind: "turn-end", isError, text },
        { kind: "state", state: SESSION_STATES.idle },
      ]);
    }
    default:
      return withId([]);
  }
};

/** A message for Claude Code's stream-json input. */
export const claudeUserMessage = (text: string): string =>
  `${JSON.stringify({ type: "user", message: { role: "user", content: text } })}\n`;
