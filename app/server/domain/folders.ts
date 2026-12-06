import { isAbsolute, join, normalize } from "node:path";

export class FolderRequestError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "FolderRequestError";
  }
}

const LISTED_LINE = /^(?:added|already)\t(.+)$/m;

/** The path `ns projects add` recorded, as it printed it: the folder's real path, which the list keeps. */
export const listedPathOf = (stdout: string): string | null => LISTED_LINE.exec(stdout)?.[1]?.trim() ?? null;

const expandHome = (path: string, home: string): string => {
  if (path === "~") return home;
  return path.startsWith("~/") ? join(home, path.slice(2)) : path;
};

/** A typed or pasted folder as an absolute path: `~` means the person's home, and a relative path is refused. */
export const resolveFolder = (input: string, home: string): string => {
  const trimmed = input.trim();
  if (trimmed === "") throw new FolderRequestError("name a folder");
  if (trimmed.includes("\0")) throw new FolderRequestError("a folder path cannot hold a null character");
  const expanded = expandHome(trimmed, home);
  if (!isAbsolute(expanded)) throw new FolderRequestError(`give the whole path from the top, not ${trimmed}`);
  return normalize(expanded);
};
