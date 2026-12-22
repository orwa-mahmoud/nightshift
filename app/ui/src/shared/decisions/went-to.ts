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

/** A plan has a folder of its own holding its list; one kept as a single file, as earlier versions did, has the same key. */
const PLAN_FILE = /(?:^|\/)plans\/([^/]+?)(?:\/[^/]+)?\.md$/;
/** A draft's file ends in its id. */
const DRAFT_FILE = /(?:^|\/)drafts\/(?:[^/]*-)?([^/-]+)\.md$/;

/** The waiting plan or the draft a record's link opens. */
const takenUpAt = (href: string): (Pick<WentTo, "kind"> & { readonly id: string }) | null => {
  const [file = ""] = href.split("#");
  const plan = PLAN_FILE.exec(file)?.[1];
  if (plan !== undefined) return { kind: "plan", id: decodeURIComponent(plan) };
  const draft = DRAFT_FILE.exec(file)?.[1];
  return draft === undefined ? null : { kind: "draft", id: draft };
};

/** The plan the link in `text` opens, with the app's own link to its page; null when it links to none. */
export const planTaken = (projectId: string, text: string): Pick<WentTo, "title" | "link"> | null => {
  for (const run of parseInline(text)) {
    const at = run.kind === "link" ? takenUpAt(run.href) : null;
    if (run.kind === "link" && at?.kind === "plan") return { title: plainText(run.children), link: projectPlanPath(projectId, at.id) };
  }
  return null;
};

/** The plan or the draft that took a decision up; null for any other answer. */
export const wentTo = (decision: ProjectDecision): WentTo | null => {
  if (decision.state !== DECISION_STATES.followUp && decision.state !== DECISION_STATES.later) return null;
  // The last such link in the text: an answer says where its question went at its end.
  const link = parseInline(decision.text).findLast((run): run is Link => run.kind === "link" && takenUpAt(run.href) !== null);
  const at = link === undefined ? null : takenUpAt(link.href);
  if (link === undefined || at === null) return null;
  const title = plainText(link.children);
  if (at.kind === "plan") return { kind: at.kind, title, link: projectPlanPath(decision.projectId, at.id) };
  const shown = new URLSearchParams({ [HIGHLIGHT_PARAM]: `${DESTINATION_KINDS.draft}:${at.id}` });
  return { kind: at.kind, title, link: `${projectTabPath(decision.projectId, "drafts")}&${shown.toString()}` };
};
