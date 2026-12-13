import { RUN_PATHS } from "@contracts/runs";
import { fillPath } from "@shared/api/paths";

const encodeSegments = (path: string): string => path.split("/").map(encodeURIComponent).join("/");

/** The address of an image in the run's receipts folder, by its path inside that folder. */
export const receiptImageUrl = (projectId: string, runId: string, path: string): string =>
  fillPath(RUN_PATHS.image, { projectId, runId }).replace("*", encodeSegments(path));

/** The address that shows a Markdown record as the file it is, by its path in the project. */
export const recordFileUrl = (projectId: string, path: string): string => fillPath(RUN_PATHS.recordFile, { projectId }).replace("*", encodeSegments(path));
