import type { CleanCandidate } from "@contracts/health";

const SEPARATORS = ["/", "\\"] as const;

/** A path as the project names it when it lies inside the project, else as written. */
export const pathInProject = (projectPath: string | null, path: string): string => {
  if (projectPath === null || projectPath === "") return path;
  const root = SEPARATORS.some((separator) => projectPath.endsWith(separator)) ? projectPath.slice(0, -1) : projectPath;
  const inside = SEPARATORS.find((separator) => path.startsWith(`${root}${separator}`));
  return inside === undefined ? path : path.slice(root.length + inside.length);
};

/** The bytes a set of leftovers holds. */
export const bytesOf = (files: readonly Pick<CleanCandidate, "bytes">[]): number => files.reduce((sum, file) => sum + file.bytes, 0);
