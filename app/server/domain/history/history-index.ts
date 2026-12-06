import type { FiledShift } from "../../../contracts/history.js";

export interface ParsedHistoryIndex {
  readonly entries: readonly FiledShift[];
  readonly condensed: string | null;
}

const CONDENSED = "Condensed history";

const field = (line: string): { key: string; value: string } | undefined => {
  const at = line.indexOf(": ");
  if (at <= 0) return undefined;
  return { key: line.slice(0, at).trim().toLowerCase(), value: line.slice(at + 2).trim() };
};

const headingOf = (heading: string): { folder: string; title: string; version: string | null } => {
  const marker = heading.includes(" — ") ? " — " : heading.includes(" - ") ? " - " : null;
  const at = marker === null ? -1 : heading.indexOf(marker);
  const folder = (at === -1 ? heading : heading.slice(0, at)).trim();
  const right = (at === -1 ? heading : heading.slice(at + (marker?.length ?? 0))).trim();
  const version = /^(.*)\s+\(([^)]+)\)$/.exec(right);
  const title = version?.[1]?.trim();
  if (title !== undefined && title !== "" && version?.[2] !== undefined) return { folder, title, version: version[2] };
  return { folder, title: right === "" ? folder : right, version: null };
};

const hostOf = (
  value: string | undefined,
): Pick<FiledShift, "hostLine" | "host" | "shiftId" | "workTarget" | "branch" | "base"> => {
  if (value === undefined) return { hostLine: null, host: null, shiftId: null, workTarget: null, branch: null, base: null };
  const bits = value.split(" · ");
  const branchBit = bits.find((bit) => bit.startsWith("branch "));
  let branch: string | null = null;
  let base: string | null = null;
  if (branchBit !== undefined) {
    const rest = branchBit.slice("branch ".length);
    const from = rest.lastIndexOf(" from ");
    if (from >= 0) {
      branch = rest.slice(0, from).trim() || null;
      base = rest.slice(from + " from ".length).trim() || null;
    } else branch = rest.trim() || null;
  }
  const shift = bits.find((bit) => bit.startsWith("shift "));
  const target = bits.find((bit) => bit.startsWith("work target:"));
  return {
    hostLine: value,
    host: bits[0]?.trim() || null,
    shiftId: shift === undefined ? null : shift.slice("shift ".length).trim() || null,
    workTarget: target === undefined ? null : target.slice("work target:".length).trim() || null,
    branch,
    base,
  };
};

const value = (fields: ReadonlyMap<string, string>, key: string): string | null => fields.get(key) ?? null;

const entryOf = (heading: string, body: string): FiledShift => {
  const fields = new Map<string, string>();
  let fenced = false;
  for (const raw of body.split(/\r?\n/)) {
    const line = raw.trim();
    if (line.startsWith("```")) {
      fenced = !fenced;
      continue;
    }
    const parsed = field(line);
    if (parsed !== undefined) fields.set(parsed.key, parsed.value);
  }
  const title = headingOf(heading);
  return {
    folder: title.folder,
    title: title.title,
    version: title.version,
    objective: value(fields, "objective"),
    contracts: value(fields, "contracts"),
    verification: value(fields, "verification"),
    sources: value(fields, "sources"),
    limits: value(fields, "limits"),
    ...hostOf(fields.get("host")),
    outcome: value(fields, "outcome"),
    evidence: value(fields, "evidence"),
    commits: value(fields, "commits"),
    duration: value(fields, "duration"),
    usage: value(fields, "usage"),
    ending: value(fields, "ending"),
    openItems: value(fields, "open items"),
    earlier: value(fields, "earlier"),
    recordGaps: value(fields, "record gaps"),
  };
};

/** Filed shifts in the order the index lists them. The condensed section is not a shift. */
export const parseHistoryIndex = (text: string): ParsedHistoryIndex => {
  const entries: FiledShift[] = [];
  let condensed: string | null = null;
  for (const part of text.split(/^## /m).slice(1)) {
    const breakAt = part.indexOf("\n");
    const heading = (breakAt === -1 ? part : part.slice(0, breakAt)).trim();
    const body = breakAt === -1 ? "" : part.slice(breakAt + 1);
    if (heading === "") continue;
    if (heading === CONDENSED) {
      const textBody = body.trim();
      condensed = textBody === "" ? null : textBody;
      continue;
    }
    entries.push(entryOf(heading, body));
  }
  return { entries, condensed };
};
