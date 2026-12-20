import { GO_ACTION } from "@contracts/delegation";
import { matchPath } from "react-router";
import { PROJECT_SHIFT_PATH, projectShiftPath } from "../project-tabs";

/** The keys of the actions a representative finds, guides and works with; screens and agents call the same ones. */
export const REPRESENTATIVE_KEYS = {
  find: "assistant.find",
  go: GO_ACTION,
  conversation: "assistant.conversation",
  relay: "assistant.relay",
  convene: "assistant.council.convene",
  join: "assistant.council.join",
  prepare: "assistant.shift.prepare",
  progress: "assistant.shift.progress",
  startShift: "assistant.shift.start",
  report: "assistant.shift.report",
  stopShift: "assistant.shift.stop",
  showShift: "assistant.shift.show",
} as const;

/** What an element answers to when a destination highlights it: a kind and an id, such as `shift:2026-12-12`. */
export const GUIDE_TARGET_ATTRIBUTE = "data-guide-target";

export const guideTarget = (kind: string, id: string): string => `${kind}:${id}`;

const FLOOR_PATH = `${PROJECT_SHIFT_PATH}/floor` as const;

/** The shift a page is about, and whether it shows it on the Floor; null on any other page. */
export const shiftOnPage = (pathname: string): { readonly projectId: string; readonly shiftId: string; readonly floor: boolean } | null => {
  const floor = matchPath(FLOOR_PATH, pathname);
  const { projectId, shiftId } = (floor ?? matchPath(`${PROJECT_SHIFT_PATH}/*`, pathname))?.params ?? {};
  return projectId === undefined || shiftId === undefined ? null : { projectId, shiftId, floor: floor !== null };
};

/** The page a shift is shown on: its list, or the same work on the Floor. */
export const shiftPagePath = (projectId: string, shiftId: string, floor: boolean): string => `${projectShiftPath(projectId, shiftId)}${floor ? "/floor" : ""}`;

/** Whether the page may send work: the Floor of a shift that is over is a replay, and a replay never does. */
export const dispatchAllowed = (pathname: string, isLive: (projectId: string, shiftId: string) => boolean): boolean => {
  const shift = shiftOnPage(pathname);
  return shift === null || !shift.floor || isLive(shift.projectId, shift.shiftId);
};

/** A path the app's own router opens: inside the app, never another origin. */
export const isAppPath = (path: string): boolean => path.startsWith("/") && !path.startsWith("//") && !path.startsWith("/\\");
