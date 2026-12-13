import type { Destination } from "@contracts/delegation";
import { matchPath } from "react-router";
import { fillPath } from "../api/paths";
import { PROJECT_PATH, PROJECT_RUN_PATH, projectRunPath } from "../project-tabs";

/** The keys of the actions a representative finds, guides and works with; screens and agents call the same ones. */
export const REPRESENTATIVE_KEYS = {
  find: "assistant.find",
  go: "assistant.go",
  conversation: "assistant.conversation",
  relay: "assistant.relay",
  convene: "assistant.council.convene",
  join: "assistant.council.join",
  prepare: "assistant.shift.prepare",
  progress: "assistant.run.progress",
  startRun: "assistant.run.start",
  report: "assistant.run.report",
  stopRun: "assistant.run.stop",
} as const;

/** What an element answers to when a destination highlights it: a kind and an id, such as `run:2026-12-12`. */
export const GUIDE_TARGET_ATTRIBUTE = "data-guide-target";

export const guideTarget = (kind: string, id: string): string => `${kind}:${id}`;

/** The pages the replay of a shift is watched on: they show what happened, and dispatch nothing. */
const REPLAY_PATHS = [`${PROJECT_RUN_PATH}/floor`] as const;

/** Whether the page at this path may send work: a replay or a read-only visit never does. */
export const dispatchAllowed = (pathname: string): boolean => !REPLAY_PATHS.some((path) => matchPath(path, pathname) !== null);

/** A path the app's own router opens: inside the app, never another origin. */
export const isAppPath = (path: string): boolean => path.startsWith("/") && !path.startsWith("//") && !path.startsWith("/\\");

const withoutQuery = (path: string): string => path.split(/[?#]/, 1)[0] ?? path;

/**
 * The pages a guide passes through on the way to a destination, each opened in turn so Back
 * retraces them: its project, its run, then the place itself.
 */
export const guideSteps = (destination: Destination): readonly string[] => {
  const steps: string[] = [];
  const target = withoutQuery(destination.path);
  if (destination.projectId !== null) steps.push(fillPath(PROJECT_PATH, { projectId: destination.projectId }));
  if (destination.projectId !== null && destination.runId !== null) steps.push(projectRunPath(destination.projectId, destination.runId));
  const before = steps.filter((step) => step !== target && target.startsWith(step));
  return [...before, destination.path];
};
