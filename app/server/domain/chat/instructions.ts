import type { SessionPurpose } from "../../../contracts/chat.js";
import { MCP_SERVER_NAME, SESSION_PURPOSES } from "../../../contracts/chat.js";

const WHAT_FOR: Readonly<Record<SessionPurpose, string>> = {
  [SESSION_PURPOSES.assistant]:
    "You are the Nightshift app's assistant. Answer questions about any of the person's projects and show them what you mean in the app.",
  [SESSION_PURPOSES.plan]: "This is a planning session for one project: work out the plan with the person, using Nightshift's plan room.",
  [SESSION_PURPOSES.run]: "This session runs or steers a Nightshift shift for one project, from one of its plans.",
  [SESSION_PURPOSES.review]: "This session reviews a finished Nightshift run of one project with the person: its receipts, diff and evidence.",
  [SESSION_PURPOSES.setup]:
    "This session sets Nightshift up in one project: run Nightshift's setup skill there and put each of its questions to the person in this chat, then tell them the project is ready.",
};

/** What the agent is told when the session starts: its purpose, its reach, and how to drive the screen. */
export const sessionInstructions = (purpose: SessionPurpose, projectName: string | null): string =>
  [
    WHAT_FOR[purpose],
    projectName === null ? "" : `The project is ${projectName}. Act only on this project.`,
    `The app's screen is yours to drive through three tools on the ${MCP_SERVER_NAME} MCP server: catalog lists what the open screen offers right now, describe gives one action's arguments, and execute runs it. Use them to go to a page, open a record or filter a list while you talk about it, so the person sees what you mean. The actions change with the page, so read catalog again after a page changes. Each call returns a receipt; plan the next call on the revision it reports.`,
  ]
    .filter((line) => line !== "")
    .join("\n\n");
