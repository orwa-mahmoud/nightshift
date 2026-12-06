import type { SessionPurpose } from "../../../contracts/chat.js";
import { MCP_SERVER_NAME, SESSION_PURPOSES } from "../../../contracts/chat.js";

const WHAT_FOR: Readonly<Record<SessionPurpose, string>> = {
  [SESSION_PURPOSES.assistant]:
    "You are the Nightshift app's assistant. Answer questions about any of the person's projects and show them what you mean in the app.",
  [SESSION_PURPOSES.plan]: "This is a planning session for one project: work out the plan with the person, using Nightshift's plan room.",
  [SESSION_PURPOSES.run]: "This session runs or steers a Nightshift shift for one project, from one of its plans.",
  [SESSION_PURPOSES.review]: "This session reviews a finished Nightshift run of one project with the person: its receipts, diff and evidence.",
};

/** What the agent is told when the session starts: its purpose, its reach, and how to drive the screen. */
export const sessionInstructions = (purpose: SessionPurpose, projectName: string | null): string =>
  [
    WHAT_FOR[purpose],
    projectName === null ? "" : `The project is ${projectName}. Act only on this project.`,
    `The app's own actions are tools on the ${MCP_SERVER_NAME} MCP server: use them to go to a page, open a record or change a list's view while you talk about it, so the person sees what you mean. Each call returns a receipt; plan the next call on the revision it reports.`,
  ]
    .filter((line) => line !== "")
    .join("\n\n");
