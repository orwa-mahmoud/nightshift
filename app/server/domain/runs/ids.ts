/**
 * A filed run's id is `<date>~<name>`. `~` is not part of a run name, so the date and the name
 * come apart again without looking at the disk.
 */
export const FILED_SEPARATOR = "~";

const LIVE_NAME = /^[a-z0-9][a-z0-9-]*$/;
const FILED_ID = /^(\d{4}-\d{2}-\d{2})~([a-z0-9][a-z0-9-]*)$/;
const HELPER_NAME = /^(.+)-(helper|review)-([a-z0-9]+)$/;

export type ParsedRunId =
  | { readonly place: "live"; readonly name: string }
  | { readonly place: "filed"; readonly filedOn: string; readonly name: string };

export const parseRunId = (id: string): ParsedRunId | undefined => {
  const filed = FILED_ID.exec(id);
  if (filed?.[1] !== undefined && filed[2] !== undefined) return { place: "filed", filedOn: filed[1], name: filed[2] };
  if (LIVE_NAME.test(id)) return { place: "live", name: id };
  return undefined;
};

/** The name `ns --run` takes: the folder name, without the archive date. */
export const nsRunName = (id: string): string => parseRunId(id)?.name ?? id;

export const isLiveRunName = (name: string): boolean => LIVE_NAME.test(name);

export const shiftRunId = (filedOn: string | null, name: string): string =>
  filedOn === null ? name : `${filedOn}${FILED_SEPARATOR}${name}`;

export interface HelperName {
  readonly parent: string;
  readonly role: "helper" | "review";
  readonly itemId: string;
}

export const helperNameParts = (name: string): HelperName | undefined => {
  const match = HELPER_NAME.exec(name);
  if (match?.[1] === undefined || (match[2] !== "helper" && match[2] !== "review") || match[3] === undefined) return undefined;
  if (!LIVE_NAME.test(match[1])) return undefined;
  return { parent: match[1], role: match[2], itemId: match[3] };
};

export const helperRunId = (filedOn: string | null, parent: string, role: HelperName["role"], itemId: string): string =>
  shiftRunId(filedOn, `${parent}-${role}-${itemId}`);

/** A file id in one URL segment. Receipt paths use `/` and run names never use `~`. */
export const evidenceFileId = (runRelative: string): string => runRelative.split("/").join(FILED_SEPARATOR);

export const evidenceFilePath = (id: string): string => id.split(FILED_SEPARATOR).join("/");
