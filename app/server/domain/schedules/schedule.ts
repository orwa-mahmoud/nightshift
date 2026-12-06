/** A schedule as its Markdown record holds it, the fields the scheduler acts on. */
export interface Schedule {
  readonly id: string;
  readonly scope: "project" | "person";
  /** The project a project schedule belongs to; null for a person-wide one. */
  readonly projectPath: string | null;
  readonly name: string;
  readonly active: boolean;
  readonly cadence: "minutes" | "hours" | "daily" | "weekly" | "monthly" | "once";
  readonly every: number | null;
  /** `HH:MM`, the person's local time unless `timezone` names a zone. */
  readonly time: string | null;
  /** Lower-case three-letter names: mon, tue, … */
  readonly weekdays: readonly string[];
  readonly monthday: number | null;
  /** `YYYY-MM-DD`, for a schedule that runs once. */
  readonly date: string | null;
  readonly timezone: string | null;
  readonly kind: "prompt" | "plan";
  readonly prompt: string | null;
  readonly plan: string | null;
  readonly skill: string | null;
  readonly context: string | null;
  readonly host: string | null;
  readonly model: string | null;
  readonly effort: string | null;
  readonly overlap: "skip" | "queue";
  readonly missed: "run" | "skip";
  /** The most minutes one run may take; null for no limit. */
  readonly limitMinutes: number | null;
  /** Paused until this day (`YYYY-MM-DD`), inclusive. */
  readonly until: string | null;
  readonly projects: readonly string[];
  /** When the schedule was made, as an instant; the first due time is after it. */
  readonly createdAt: Date;
  readonly file: string;
}

export class InvalidScheduleError extends Error {
  constructor(readonly file: string, readonly field: string, readonly value: string) {
    super(`the schedule ${file} has a ${field} the app cannot read: ${JSON.stringify(value)}`);
    this.name = "InvalidScheduleError";
  }
}

const CADENCES = ["minutes", "hours", "daily", "weekly", "monthly", "once"] as const;
const TIME = /^([01]\d|2[0-3]):([0-5]\d)$/;
const DATE = /^\d{4}-\d{2}-\d{2}$/;
/** `2026-12-06 06:30 (UTC+04:00)`, the plugin's local stamp. */
const STAMP = /^(\d{4}-\d{2}-\d{2}) (\d{2}):(\d{2}) \(UTC([+-])(\d{2}):(\d{2})\)$/;

/** Splits a record into its front matter and its `## Section` bodies. */
export const readRecord = (text: string): { header: Map<string, string>; sections: Map<string, string> } => {
  const header = new Map<string, string>();
  const sections = new Map<string, string>();
  const match = /^---\n([\s\S]*?)\n---\n?([\s\S]*)$/.exec(text.replace(/\r\n/g, "\n"));
  if (match === null) return { header, sections };
  for (const line of (match[1] ?? "").split("\n")) {
    const colon = line.indexOf(":");
    if (colon > 0) header.set(line.slice(0, colon).trim(), line.slice(colon + 1).trim());
  }
  let current: string | undefined;
  const lines: string[] = [];
  const flush = () => {
    if (current !== undefined) sections.set(current, lines.join("\n").trim());
    lines.length = 0;
  };
  for (const line of (match[2] ?? "").split("\n")) {
    const heading = /^## (.+)$/.exec(line);
    if (heading !== null) {
      flush();
      current = (heading[1] ?? "").trim().toLowerCase();
    } else if (current !== undefined) {
      lines.push(line);
    }
  }
  flush();
  return { header, sections };
};

export const parseStamp = (value: string): Date | null => {
  const match = STAMP.exec(value);
  if (match === null) return null;
  const [, day, hour, minute, sign, offsetHours, offsetMinutes] = match;
  const offset = (sign === "-" ? -1 : 1) * (Number(offsetHours) * 60 + Number(offsetMinutes));
  const utc = Date.parse(`${day ?? ""}T${hour ?? ""}:${minute ?? ""}:00Z`);
  return Number.isNaN(utc) ? null : new Date(utc - offset * 60_000);
};

/** Reads a schedule record; a field the scheduler cannot act on is an error naming the field. */
export const parseSchedule = (text: string, file: string, projectPath: string | null): Schedule => {
  const { header, sections } = readRecord(text);
  const get = (key: string): string | null => {
    const value = header.get(key);
    return value === undefined || value === "" ? null : value;
  };
  const required = (key: string): string => {
    const value = get(key);
    if (value === null) throw new InvalidScheduleError(file, key, "");
    return value;
  };
  const cadence = required("cadence");
  if (!(CADENCES as readonly string[]).includes(cadence)) throw new InvalidScheduleError(file, "cadence", cadence);
  const number = (key: string): number | null => {
    const value = get(key);
    if (value === null) return null;
    const parsed = Number.parseInt(value, 10);
    if (!Number.isInteger(parsed) || parsed < 1 || String(parsed) !== value) throw new InvalidScheduleError(file, key, value);
    return parsed;
  };
  const time = get("time");
  if (time !== null && !TIME.test(time)) throw new InvalidScheduleError(file, "time", time);
  const date = get("date");
  if (date !== null && !DATE.test(date)) throw new InvalidScheduleError(file, "date", date);
  const until = get("until");
  if (until !== null && !DATE.test(until)) throw new InvalidScheduleError(file, "until", until);
  const created = parseStamp(required("created"));
  if (created === null) throw new InvalidScheduleError(file, "created", get("created") ?? "");
  const kind = required("kind");
  if (kind !== "prompt" && kind !== "plan") throw new InvalidScheduleError(file, "kind", kind);
  const scope = required("scope");
  if (scope !== "project" && scope !== "person") throw new InvalidScheduleError(file, "scope", scope);
  const list = (key: string): string[] =>
    (get(key) ?? "")
      .split(",")
      .map((item) => item.trim())
      .filter((item) => item !== "");
  return {
    id: required("id"),
    scope,
    projectPath,
    name: required("name"),
    active: get("status") !== "paused",
    cadence: cadence as Schedule["cadence"],
    every: number("every"),
    time,
    weekdays: list("weekdays").map((day) => day.toLowerCase()),
    monthday: number("monthday"),
    date,
    timezone: get("timezone"),
    kind,
    prompt: sections.get("prompt") ?? null,
    plan: get("plan"),
    skill: get("skill"),
    context: sections.get("context") ?? null,
    host: get("host"),
    model: get("model"),
    effort: get("effort"),
    overlap: get("overlap") === "queue" ? "queue" : "skip",
    missed: get("missed") === "skip" ? "skip" : "run",
    limitMinutes: number("limit"),
    until,
    projects: list("projects"),
    createdAt: created,
    file,
  };
};
