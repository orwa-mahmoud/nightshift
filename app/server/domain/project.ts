import { createHash } from "node:crypto";
import { posix, win32 } from "node:path";
import type { ProjectState, ProjectSummary } from "../../contracts/projects.js";
import { trimTrailing } from "./text.js";

const ID_LENGTH = 12;

/** A stable id for a project path, safe in a URL. */
export const projectIdOf = (path: string): string =>
  createHash("sha256").update(path).digest("base64url").slice(0, ID_LENGTH);

/** The folder's own name, on either path style. */
export const projectNameOf = (path: string): string => {
  const trimmed = trimTrailing(path, String.raw`\/`);
  const name = trimmed.includes("\\") ? win32.basename(trimmed) : posix.basename(trimmed);
  return name === "" ? path : name;
};

export const toProjectSummary = (path: string, state: ProjectState): ProjectSummary => ({
  id: projectIdOf(path),
  name: projectNameOf(path),
  path,
  state,
});
