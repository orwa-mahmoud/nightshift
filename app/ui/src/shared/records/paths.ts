import { SHIFT_PATHS } from "@contracts/shifts";
import { fillPath } from "@shared/api/paths";
import { withPass } from "@shared/api/session";
import type { BlockContext } from "@shared/markdown/Blocks";

const encodeSegments = (path: string): string => path.split("/").map(encodeURIComponent).join("/");

/** The address of an image in the shift's receipts folder, by its path inside that folder. */
export const receiptImageUrl = (projectId: string, shiftId: string, path: string): string =>
  fillPath(SHIFT_PATHS.image, { projectId, shiftId }).replace("*", encodeSegments(path));

/** Where a Markdown record's file is read, by its path in the project, or in full when its records are outside the project. */
export const recordFilePath = (projectId: string, path: string): string => {
  // An address has no empty part, so the `/` that opens a full path is encoded with the rest of it.
  const file = path.startsWith("/") ? encodeURIComponent(path) : encodeSegments(path);
  return fillPath(SHIFT_PATHS.recordFile, { projectId }).replace("*", file);
};

/** The address that shows that file in a tab of its own. */
export const recordFileUrl = (projectId: string, path: string): string => withPass(recordFilePath(projectId, path));

/** A Markdown record's file name. */
export const MARKDOWN_FILE = /\.md$/i;

/** The path in the project that a relative link written in the file at `from` names; null when it leaves the project. */
export const linkedPath = (from: string, href: string): string | null => {
  const parts = from.split("/").slice(0, -1);
  for (const segment of href.split("/")) {
    if (segment === "" || segment === ".") continue;
    if (segment !== "..") parts.push(segment);
    else if (parts.pop() === undefined) return null;
  }
  return parts.join("/");
};

/**
 * How the record at `from` reads: its wrapped lines flow as the prose they are, and another Markdown
 * record it links to opens as that file; a link out of the project stays text.
 */
export const recordLinks = (projectId: string, from: string | null): BlockContext => ({
  softBreaks: true,
  link: (href) => {
    // A link may name a place in the record, such as a plan's item.
    const [file = ""] = href.split("#");
    if (from === null || !MARKDOWN_FILE.test(file)) return null;
    const path = linkedPath(from, file);
    return path === null ? null : { file: { projectId, path } };
  },
});
