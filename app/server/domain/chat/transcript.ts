import type { ChatEvent, ChatSessionSummary } from "../../../contracts/chat.js";

/** The transcript's opening lines for a new session. */
export const transcriptHeader = (session: ChatSessionSummary): string =>
  `# ${session.title}\n\n- host: ${session.host}${session.model === null ? "" : ` · model ${session.model}`}\n- purpose: ${session.purpose}${session.projectId === null ? "" : ` · project ${session.projectId}`}\n- started: ${session.createdAt}\n`;

/** What an event adds to the transcript, as Markdown; streaming deltas add nothing, the full message does. */
export const transcriptLines = (event: ChatEvent, at: string): string => {
  switch (event.kind) {
    case "message":
      return `\n## ${event.role === "user" ? "Person" : "Agent"} · ${at}\n\n${event.text}\n\n`;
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
      return "";
  }
};

/** The note a transcript gets when the host changes mid-conversation. */
export const hostChangeLine = (from: string, to: string, at: string): string =>
  `---\n\n_Moved from ${from} to ${to} · ${at}_\n\n`;
