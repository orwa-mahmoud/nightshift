import type { ChatEvent, ChatSessionSummary, TranscriptEntry } from "../../../contracts/chat.js";

/** The transcript's opening lines for a new session. */
export const transcriptHeader = (session: ChatSessionSummary): string => {
  const model = session.model === null ? "" : " · model " + session.model;
  const project = session.projectId === null ? "" : " · project " + session.projectId;
  return `# ${session.title}\n\n- host: ${session.host}${model}\n- purpose: ${session.purpose}${project}\n- started: ${session.createdAt}\n`;
};

/** What an event adds to the transcript, as Markdown; streaming deltas add nothing, the full message does. A reply names its agent. */
export const transcriptLines = (event: ChatEvent, at: string, host: string): string => {
  switch (event.kind) {
    case "message":
      return event.role === "user" ? `\n## Person · ${at}\n\n${event.text}\n\n` : `\n## Agent · ${host} · ${at}\n\n${event.text}\n\n`;
    case "tool-call":
      return `- tool \`${event.name}\` · ${at}\n`;
    case "tool-result":
      return event.isError ? `- tool failed · ${at}: ${event.text.slice(0, 500)}\n` : "";
    case "permission-request":
      return `- asked to use \`${event.tool}\` · ${at}\n`;
    case "question":
      return `- asked: ${event.questions.map((question) => question.question).join(" / ")} · ${at}\n`;
    case "turn-end":
      return event.isError ? `- the turn failed · ${at}: ${event.text}\n\n` : "";
    case "error":
      return `- error · ${at}: ${event.message}\n\n`;
    case "text-delta":
    case "state":
    case "ask-closed":
      return "";
  }
};

/** The note a transcript gets when the host changes mid-conversation. */
export const hostChangeLine = (from: string, to: string, at: string): string =>
  `---\n\n_Moved from ${from} to ${to} · ${at}_\n\n`;

const MESSAGE_HEADING = /^## (Person|Agent)(?: · ([a-z]+))? · (\S+)$/;
/** The note lines `transcriptLines` writes; a message's own list items never match them. */
const NOTE_LINE = /^- (tool `[^`]+`|asked to use `[^`]+`|asked: .*|tool failed|the turn failed|error) · ([\d-]{10}T[\d:.]+Z)(?:: (.*))?$/;
const HOST_CHANGE = /^_Moved from (\S+) to (\S+) · (\S+)_$/;

/** A note line, or a host change, read back as a note entry. */
const noteOf = (line: string): TranscriptEntry | undefined => {
  const note = NOTE_LINE.exec(line);
  if (note?.[1] !== undefined && note[2] !== undefined) return { kind: "note", at: note[2], text: note[3] === undefined ? note[1] : `${note[1]}: ${note[3]}` };
  const moved = HOST_CHANGE.exec(line);
  if (moved?.[1] !== undefined && moved[2] !== undefined && moved[3] !== undefined) return { kind: "note", at: moved[3], text: `moved from ${moved[1]} to ${moved[2]}` };
  return undefined;
};

/** A transcript read back into turns and notes, oldest first; the opening header is left out. */
export const parseTranscript = (markdown: string): TranscriptEntry[] => {
  const entries: TranscriptEntry[] = [];
  let message: { role: "person" | "agent"; host: string | null; at: string; lines: string[] } | null = null;
  const close = () => {
    if (message !== null) entries.push({ kind: "message", role: message.role, host: message.host, at: message.at, text: message.lines.join("\n").trim() });
    message = null;
  };
  for (const line of markdown.replaceAll("\r\n", "\n").split("\n")) {
    const heading = MESSAGE_HEADING.exec(line);
    if (heading?.[1] !== undefined && heading[3] !== undefined) {
      close();
      message = { role: heading[1] === "Person" ? "person" : "agent", host: heading[2] ?? null, at: heading[3], lines: [] };
      continue;
    }
    const note = noteOf(line);
    if (note !== undefined || line === "---") {
      close();
      if (note !== undefined) entries.push(note);
      continue;
    }
    message?.lines.push(line);
  }
  close();
  return entries;
};

/** How much of an earlier transcript a new agent is handed, from the end: enough to carry on, small enough to start fast. */
export const HANDOFF_LIMIT_CHARS = 60_000;

type MessageEntry = Extract<TranscriptEntry, { kind: "message" }>;

const speakerOf = (entry: MessageEntry): string => {
  if (entry.role === "person") return "The person";
  return entry.host === null ? "The agent" : `The agent (${entry.host})`;
};

/** What an agent that takes over a conversation is told about it, or null when nothing was said yet. */
export const handoffContext = (markdown: string, limit = HANDOFF_LIMIT_CHARS): string | null => {
  const entries = parseTranscript(markdown).filter((entry): entry is MessageEntry => entry.kind === "message");
  if (entries.length === 0) return null;
  const body = entries.map((entry) => `${speakerOf(entry)} at ${entry.at}:\n${entry.text}`).join("\n\n");
  const kept = body.length > limit ? `…\n${body.slice(body.length - limit)}` : body;
  return `This conversation started earlier, before you joined it. Carry it on from where it stands. What was said so far, oldest first:\n\n${kept}`;
};
