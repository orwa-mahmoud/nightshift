import { DESTINATION_KINDS, HIGHLIGHT_PARAM } from "@contracts/delegation";
import { DECISION_STATES } from "@contracts/plans";
import { type Inline, parseInline, plainText } from "../markdown/parse";
import { projectPlanPath, projectTabPath } from "../project-tabs";
import type { ProjectDecision } from "./answer";

/** Where an answer put its question: a plan's item or a draft, with the app's own link to it. */
export interface WentTo {
  readonly kind: "plan" | "draft";
  readonly title: string;
  readonly link: string;
}

type Link = Extract<Inline, { kind: "link" }>;
const RECORD_FILE = ".md";

/** The waiting plan or draft a record's link opens: its folder under `staging/` and its file's name. */
const stagedAt = (href: string): { readonly folder: string; readonly stem: string } | null => {
  const [file = "", folder = "", parent] = (href.split("#")[0] ?? "").split("/").reverse();
  return parent === "staging" && file.endsWith(RECORD_FILE) ? { folder, stem: file.slice(0, -RECORD_FILE.length) } : null;
};

/** A draft's file ends in its id. */
const draftIdOf = (stem: string): string => stem.slice(stem.lastIndexOf("-") + 1);

export const wentTo = (decision: ProjectDecision): WentTo | null => {
  if (decision.state !== DECISION_STATES.followUp && decision.state !== DECISION_STATES.later) return null;
  // The last such link in the text: an answer says where its question went at its end.
  const link = parseInline(decision.text).findLast((run): run is Link => run.kind === "link" && stagedAt(run.href) !== null);
  const at = link === undefined ? null : stagedAt(link.href);
  if (link === undefined || at === null) return null;
  const title = plainText(link.children);
  if (at.folder === "plans") return { kind: "plan", title, link: projectPlanPath(decision.projectId, decodeURIComponent(at.stem)) };
  if (at.folder !== "drafts") return null;
  const shown = new URLSearchParams({ [HIGHLIGHT_PARAM]: `${DESTINATION_KINDS.draft}:${draftIdOf(at.stem)}` });
  return { kind: "draft", title, link: `${projectTabPath(decision.projectId, "drafts")}&${shown.toString()}` };
};
