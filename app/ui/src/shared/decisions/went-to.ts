import { DESTINATION_KINDS, HIGHLIGHT_PARAM } from "@contracts/delegation";
import { DECISION_STATES } from "@contracts/plans";
import { parseInline, plainText } from "../markdown/parse";
import { projectPlanPath, projectTabPath } from "../project-tabs";
import type { ProjectDecision } from "./answer";

/** Where an answer put its question: a plan's item or a draft, with the app's own link to it. */
export interface WentTo {
  readonly kind: "plan" | "draft";
  readonly title: string;
  readonly link: string;
}

/** The record's own link to what took its question up, the last thing its answer says. */
const TAKEN_UP = /\[((?:[^\]\\]|\\.)+)\]\([^)\s]*staging\/(plans|drafts)\/([^)\s/#]+)\.md(?:#[^)\s]*)?\)/g;
/** A draft's file ends in its id. */
const DRAFT_ID = /[^-]+$/;

export const wentTo = (decision: ProjectDecision): WentTo | null => {
  if (decision.state !== DECISION_STATES.followUp && decision.state !== DECISION_STATES.later) return null;
  const [, title = "", folder, stem = ""] = [...decision.text.matchAll(TAKEN_UP)].at(-1) ?? [];
  const name = plainText(parseInline(title));
  if (folder === "plans") return { kind: "plan", title: name, link: projectPlanPath(decision.projectId, decodeURIComponent(stem)) };
  if (folder !== "drafts") return null;
  return { kind: "draft", title: name, link: `${projectTabPath(decision.projectId, "drafts")}&${new URLSearchParams({ [HIGHLIGHT_PARAM]: `${DESTINATION_KINDS.draft}:${DRAFT_ID.exec(stem)?.[0] ?? ""}` }).toString()}` };
};
