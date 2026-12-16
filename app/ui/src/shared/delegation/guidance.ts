import { GO_ACTION } from "@contracts/delegation";
import { matchPath } from "react-router";
import { PROJECT_RUN_PATH, projectRunPath } from "../project-tabs";

/** The keys of the actions a representative finds, guides and works with; screens and agents call the same ones. */
export const REPRESENTATIVE_KEYS = {
  find: "assistant.find",
  go: GO_ACTION,
  conversation: "assistant.conversation",
  relay: "assistant.relay",
  convene: "assistant.council.convene",
  join: "assistant.council.join",
  prepare: "assistant.shift.prepare",
  progress: "assistant.run.progress",
  startRun: "assistant.run.start",
  report: "assistant.run.report",
  stopRun: "assistant.run.stop",
  showRun: "assistant.run.show",
} as const;

/** What an element answers to when a destination highlights it: a kind and an id, such as `run:2026-12-12`. */
export const GUIDE_TARGET_ATTRIBUTE = "data-guide-target";

export const guideTarget = (kind: string, id: string): string => `${kind}:${id}`;

const FLOOR_PATH = `${PROJECT_RUN_PATH}/floor` as const;

/** The run a page is about, and whether it shows it on the Floor; null on any other page. */
export const runOnPage = (pathname: string): { readonly projectId: string; readonly runId: string; readonly floor: boolean } | null => {
  const floor = matchPath(FLOOR_PATH, pathname);
  const { projectId, runId } = (floor ?? matchPath(`${PROJECT_RUN_PATH}/*`, pathname))?.params ?? {};
  return projectId === undefined || runId === undefined ? null : { projectId, runId, floor: floor !== null };
};

/** The page a run is shown on: its list, or the same work on the Floor. */
export const runPagePath = (projectId: string, runId: string, floor: boolean): string => `${projectRunPath(projectId, runId)}${floor ? "/floor" : ""}`;

/** Whether the page may send work: the Floor of a run that is over is a replay, and a replay never does. */
export const dispatchAllowed = (pathname: string, isLive: (projectId: string, runId: string) => boolean): boolean => {
  const run = runOnPage(pathname);
  return run === null || !run.floor || isLive(run.projectId, run.runId);
};

/** A path the app's own router opens: inside the app, never another origin. */
export const isAppPath = (path: string): boolean => path.startsWith("/") && !path.startsWith("//") && !path.startsWith("/\\");
