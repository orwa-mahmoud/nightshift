import { posix, win32 } from "node:path";

const COMMENT = "#";

/** True for an absolute path on any system the list may have been written on. */
export const isAbsolutePath = (value: string): boolean => posix.isAbsolute(value) || win32.isAbsolute(value);

/**
 * The person's project list: one absolute path per line. Blank lines, comments and relative paths
 * are not projects. A path listed twice is one project, in the order first seen.
 */
export const parseProjectList = (text: string): string[] => {
  const seen = new Set<string>();
  const paths: string[] = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (line === "" || line.startsWith(COMMENT) || !isAbsolutePath(line) || seen.has(line)) continue;
    seen.add(line);
    paths.push(line);
  }
  return paths;
};
