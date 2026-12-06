import { TIMELINE_KINDS, type TimelineEvent, type TimelineKind } from "../../../contracts/timeline.js";
import { parseItems } from "./records.js";
import { parseSessionLine, sessionLinesFromLedger, sessionLinesFromReceipt } from "../history/sessions.js";
import { compareText, textOrNull } from "../text.js";

/** The files one shift's timeline is read from. A missing file is null. */
export interface TimelineRecords {
  readonly runId: string;
  readonly punchList: string | null;
  readonly shiftLog: string | null;
  readonly ended: string | null;
  readonly pauses: string | null;
  readonly resumes: string | null;
  readonly marks: string | null;
  readonly mornings: readonly string[];
  readonly decisions: readonly { readonly name: string; readonly markdown: string }[];
  readonly receipts: readonly { readonly name: string; readonly markdown: string }[];
  readonly ledgers: readonly { readonly name: string; readonly text: string }[];
  readonly workers: readonly { readonly itemId: string; readonly text: string }[];
}

interface ItemRef {
  readonly id: string;
  readonly number: number;
  readonly title: string;
}

interface Draft {
  readonly kind: TimelineKind;
  readonly epoch: number;
  readonly offsetMinutes: number | null;
  readonly itemId: string | null;
  readonly decisionId: string | null;
  readonly title: string | null;
}

interface RecordedTime {
  readonly epoch: number;
  readonly offsetMinutes: number;
}

/** `2026-12-01 22:10[:05]`, then its offset as `(UTC+04:00)` or `+0400`. */
const CLOCK_SOURCE = String.raw`(\d{4})-(\d{2})-(\d{2})[ T](\d{2}):(\d{2})(?::(\d{2}))?`;
const OFFSET_SOURCE = String.raw`\s+(?:\(UTC([+-])(\d{2}):(\d{2})\)|([+-])(\d{2})(\d{2}))`;
const STAMP_SOURCE = CLOCK_SOURCE + OFFSET_SOURCE;
const STAMP = new RegExp(`^${STAMP_SOURCE}$`);
const STAMP_IN = new RegExp(STAMP_SOURCE);

const ITEM_KINDS = new Set<TimelineKind>([
  TIMELINE_KINDS.itemStarted,
  TIMELINE_KINDS.itemFinished,
  TIMELINE_KINDS.helperJoined,
  TIMELINE_KINDS.helperEnded,
]);

const DECISION_KINDS = new Set<TimelineKind>([TIMELINE_KINDS.decisionParked, TIMELINE_KINDS.decisionAnswered]);

/**
 * A log line carries seconds and a notice's `created` line often does not, so the two copies of
 * one fact can disagree by up to a minute. Kinds below are one fact: the earliest time in that
 * minute is the one kept. A decision is not in this set — its file is the only copy of that fact.
 */
const SAME_MINUTE = new Set<TimelineKind>([
  TIMELINE_KINDS.start,
  TIMELINE_KINDS.clockOut,
  TIMELINE_KINDS.usageLimit,
  TIMELINE_KINDS.revival,
  TIMELINE_KINDS.itemStarted,
  TIMELINE_KINDS.itemFinished,
  TIMELINE_KINDS.helperJoined,
  TIMELINE_KINDS.helperEnded,
]);

const KIND_RANK: Readonly<Record<TimelineKind, number>> = {
  [TIMELINE_KINDS.start]: 0,
  [TIMELINE_KINDS.itemStarted]: 1,
  [TIMELINE_KINDS.helperJoined]: 2,
  [TIMELINE_KINDS.usageLimit]: 3,
  [TIMELINE_KINDS.revival]: 4,
  [TIMELINE_KINDS.decisionParked]: 5,
  [TIMELINE_KINDS.decisionAnswered]: 6,
  [TIMELINE_KINDS.helperEnded]: 7,
  [TIMELINE_KINDS.itemFinished]: 8,
  [TIMELINE_KINDS.clockOut]: 9,
};

const FINISHED = new Set(["ticked", "stopped"]);

const linesOf = (text: string | null): string[] => (text === null ? [] : text.split(/\r?\n/));

const numberOf = (value: string): number | undefined => {
  if (!/^\d+$/.test(value)) return undefined;
  const parsed = Number(value);
  return Number.isSafeInteger(parsed) ? parsed : undefined;
};

const epochOf = (value: string | undefined): number | undefined => {
  const parsed = value === undefined ? undefined : numberOf(value);
  if (parsed === undefined || parsed < 1_000_000_000 || parsed > 4_000_000_000) return undefined;
  return parsed;
};

const parseStamp = (value: string): RecordedTime | undefined => {
  const match = STAMP.exec(value.trim());
  if (match === null) return undefined;
  const year = numberOf(match[1] ?? "");
  const month = numberOf(match[2] ?? "");
  const day = numberOf(match[3] ?? "");
  const hour = numberOf(match[4] ?? "");
  const minute = numberOf(match[5] ?? "");
  const second = match[6] === undefined ? 0 : numberOf(match[6]);
  const sign = match[7] ?? match[10];
  const offsetHour = numberOf(match[8] ?? match[11] ?? "");
  const offsetMinute = numberOf(match[9] ?? match[12] ?? "");
  if (
    year === undefined ||
    month === undefined ||
    day === undefined ||
    hour === undefined ||
    minute === undefined ||
    second === undefined ||
    offsetHour === undefined ||
    offsetMinute === undefined ||
    sign === undefined ||
    month < 1 ||
    month > 12 ||
    hour > 23 ||
    minute > 59 ||
    second > 59 ||
    offsetHour > 14 ||
    offsetMinute > 59
  ) {
    return undefined;
  }
  const asUtc = new Date(Date.UTC(year, month - 1, day, hour, minute, second));
  if (asUtc.getUTCFullYear() !== year || asUtc.getUTCMonth() !== month - 1 || asUtc.getUTCDate() !== day) return undefined;
  const offsetMinutes = (sign === "-" ? -1 : 1) * (offsetHour * 60 + offsetMinute);
  return { epoch: Math.floor(asUtc.getTime() / 1000) - offsetMinutes * 60, offsetMinutes };
};

const stampIn = (value: string): RecordedTime | undefined => {
  const match = STAMP_IN.exec(value);
  return match === null ? undefined : parseStamp(match[0]);
};

const formatAt = (epoch: number, offsetMinutes: number): string => {
  const local = new Date((epoch + offsetMinutes * 60) * 1000);
  const sign = offsetMinutes < 0 ? "-" : "+";
  const abs = Math.abs(offsetMinutes);
  const hours = String(Math.floor(abs / 60)).padStart(2, "0");
  const minutes = String(abs % 60).padStart(2, "0");
  return `${local.toISOString().slice(0, 19)}${sign}${hours}:${minutes}`;
};

const itemIndex = (punchList: string | null): { byId: Map<string, ItemRef>; byNumber: Map<number, ItemRef> } => {
  const byId = new Map<string, ItemRef>();
  const byNumber = new Map<number, ItemRef>();
  for (const item of parseItems(punchList)) {
    const ref = { id: item.id, number: item.number, title: item.title };
    byId.set(item.id, ref);
    byNumber.set(item.number, ref);
  }
  return { byId, byNumber };
};

const itemFromToken = (token: string, items: ReturnType<typeof itemIndex>): ItemRef | undefined => {
  const id = /^[a-z0-9]+/.exec(token)?.[0];
  if (id !== undefined) {
    const byId = items.byId.get(id);
    if (byId !== undefined) return byId;
  }
  const numbered = /^(?:Item\s+)?(\d+)\b/.exec(token);
  const number = numbered?.[1] === undefined ? undefined : numberOf(numbered[1]);
  return number === undefined ? undefined : items.byNumber.get(number);
};

const helperItemId = (name: string, explicit: string | undefined, items: ReturnType<typeof itemIndex>): string | null => {
  if (explicit !== undefined) {
    const named = itemFromToken(explicit, items);
    if (named !== undefined) return named.id;
  }
  const suffix = /-(?:helper|review)-([a-z0-9]+)$/.exec(name);
  const fromName = suffix?.[1] === undefined ? undefined : items.byId.get(suffix[1]);
  return fromName?.id ?? suffix?.[1] ?? null;
};

const draft = (
  kind: TimelineKind,
  when: RecordedTime | undefined,
  fields: Pick<Draft, "itemId" | "decisionId" | "title">,
): Draft | undefined => {
  if (when === undefined) return undefined;
  return { kind, epoch: when.epoch, offsetMinutes: when.offsetMinutes, ...fields };
};

const none = { itemId: null, decisionId: null, title: null };

/** A shift-log message, or nothing when the line is not one of the timeline's facts. */
const fromLogMessage = (message: string, when: RecordedTime, items: ReturnType<typeof itemIndex>): Draft | undefined => {
  const helperStart = /^helper (\S+) (?:started|resumed) on item (\S+)/.exec(message);
  if (helperStart !== null) {
    return draft(TIMELINE_KINDS.helperJoined, when, {
      ...none,
      itemId: helperItemId(helperStart[1] ?? "", helperStart[2], items),
    });
  }
  const helperFinished = /^helper (\S+) finished item (\S+)/.exec(message);
  if (helperFinished !== null) {
    return draft(TIMELINE_KINDS.itemFinished, when, {
      ...none,
      itemId: helperItemId(helperFinished[1] ?? "", helperFinished[2], items),
    });
  }
  const helperCommitted = /^helper (\S+) committed item (\S+)/.exec(message);
  if (helperCommitted !== null) {
    return draft(TIMELINE_KINDS.itemFinished, when, {
      ...none,
      itemId: helperItemId(helperCommitted[1] ?? "", helperCommitted[2], items),
    });
  }
  const helperEnded = /^helper (\S+) (?:clocked out|ended|stopped|exited)\b/.exec(message);
  if (helperEnded !== null) {
    return draft(TIMELINE_KINDS.helperEnded, when, { ...none, itemId: helperItemId(helperEnded[1] ?? "", undefined, items) });
  }
  const itemStarted = /^item (\d+) started\b/.exec(message);
  if (itemStarted !== null) {
    const item = itemFromToken(itemStarted[1] ?? "", items);
    return draft(TIMELINE_KINDS.itemStarted, when, { ...none, itemId: item?.id ?? null, title: item?.title ?? null });
  }
  const itemTicked = /^item (\d+) ticked\b/.exec(message);
  if (itemTicked !== null) {
    const item = itemFromToken(itemTicked[1] ?? "", items);
    return draft(TIMELINE_KINDS.itemFinished, when, { ...none, itemId: item?.id ?? null, title: item?.title ?? null });
  }
  const itemCommitted = /^item (\S+) committed\b/.exec(message);
  if (itemCommitted !== null) {
    const item = itemFromToken(itemCommitted[1] ?? "", items);
    return draft(TIMELINE_KINDS.itemFinished, when, { ...none, itemId: item?.id ?? null, title: item?.title ?? null });
  }
  if (/^shift started\b/.test(message)) return draft(TIMELINE_KINDS.start, when, none);
  if (/^shift ended\b/.test(message)) return draft(TIMELINE_KINDS.clockOut, when, none);
  if (/\brevival\b|\brevived\b|\bresumed session\b/i.test(message)) return draft(TIMELINE_KINDS.revival, when, none);
  if (/usage limit/i.test(message)) return draft(TIMELINE_KINDS.usageLimit, when, none);
  return undefined;
};

const fromShiftLog = (text: string | null, items: ReturnType<typeof itemIndex>, into: Draft[]): void => {
  for (const line of linesOf(text)) {
    const trimmed = line.trim().replace(/^- /, "");
    const at = trimmed.indexOf(" · ");
    if (at < 0) continue;
    const when = parseStamp(trimmed.slice(0, at));
    const found = when === undefined ? undefined : fromLogMessage(trimmed.slice(at + " · ".length), when, items);
    if (found !== undefined) into.push(found);
  }
};

const fromMarks = (text: string | null, items: ReturnType<typeof itemIndex>, into: Draft[]): void => {
  for (const line of linesOf(text)) {
    if (line.trim() === "") continue;
    const columns = line.split("\t");
    const epoch = epochOf(columns[0]);
    const label = columns[1] ?? "";
    const kind = columns[3] ?? "";
    if (epoch === undefined) continue;
    const when = { epoch, offsetMinutes: null };
    if (label === "arm") {
      into.push({ kind: TIMELINE_KINDS.start, epoch, offsetMinutes: null, ...none });
      continue;
    }
    if (kind !== "tick" && kind !== "") continue;
    const item = itemFromToken(label, items);
    if (item === undefined) continue;
    into.push({ kind: TIMELINE_KINDS.itemFinished, ...when, itemId: item.id, decisionId: null, title: item.title });
  }
};

const fromPauses = (text: string | null, into: Draft[]): void => {
  for (const line of linesOf(text)) {
    const [raw, reason] = line.split("\t");
    const epoch = epochOf(raw);
    if (epoch === undefined || reason === undefined || !/usage limit/i.test(reason)) continue;
    into.push({ kind: TIMELINE_KINDS.usageLimit, epoch, offsetMinutes: null, ...none });
  }
};

const fromResumes = (text: string | null, into: Draft[]): void => {
  for (const line of linesOf(text)) {
    const epoch = epochOf(line.split("\t")[0]);
    if (epoch === undefined) continue;
    into.push({ kind: TIMELINE_KINDS.revival, epoch, offsetMinutes: null, ...none });
  }
};

const receiptItemId = (name: string, items: ReturnType<typeof itemIndex>): string | null => {
  const base = name.replace(/\.tsv$/, "").replace(/\.md$/, "");
  const suffix = /-([a-z0-9]+)$/.exec(base)?.[1];
  return suffix === undefined ? null : (items.byId.get(suffix)?.id ?? null);
};

const fromSessions = (name: string, text: string, fromReceipt: boolean, items: ReturnType<typeof itemIndex>, into: Draft[]): void => {
  const itemId = receiptItemId(name, items);
  if (itemId === null) return;
  const title = items.byId.get(itemId)?.title ?? null;
  const source = fromReceipt ? sessionLinesFromReceipt(text) : sessionLinesFromLedger(text);
  for (const line of source) {
    if (parseSessionLine(line) === undefined) continue;
    const fields = line.trim().split(/[ \t]+/);
    const start = epochOf(fields[1]);
    const end = epochOf(fields[2]);
    if (start !== undefined) {
      into.push({ kind: TIMELINE_KINDS.itemStarted, epoch: start, offsetMinutes: null, itemId, decisionId: null, title });
    }
    if (end !== undefined && FINISHED.has(fields[6] ?? "")) {
      into.push({ kind: TIMELINE_KINDS.itemFinished, epoch: end, offsetMinutes: null, itemId, decisionId: null, title });
    }
  }
};

const frontMatter = (markdown: string): { fields: Map<string, string>; body: string } => {
  const match = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?/.exec(markdown);
  const fields = new Map<string, string>();
  if (match?.[1] === undefined) return { fields, body: markdown };
  for (const line of match[1].split(/\r?\n/)) {
    const at = line.indexOf(":");
    if (at <= 0) continue;
    fields.set(line.slice(0, at).trim(), line.slice(at + 1).trim());
  }
  return { fields, body: markdown.slice(match[0].length) };
};

const heading = (body: string): string => {
  for (const line of body.split(/\r?\n/)) {
    if (line.startsWith("# ")) return line.slice(2).trim();
  }
  return "";
};

const fileId = (name: string): string | null => {
  const base = name.replace(/\.md$/, "");
  const suffix = base.includes("-") ? base.slice(base.lastIndexOf("-") + 1) : base;
  return /^[a-z][a-z0-9]{3}$/.test(suffix) ? suffix : null;
};

const isNotice = (kind: string, title: string): boolean =>
  kind === "notice" || (title.startsWith("[notice]") && (/revived/i.test(title) || /usage limit/i.test(title)));

const fromDecisions = (decisions: TimelineRecords["decisions"], items: ReturnType<typeof itemIndex>, into: Draft[]): void => {
  for (const decision of decisions) {
    const matter = frontMatter(decision.markdown);
    const title = heading(matter.body);
    const when = parseStamp(matter.fields.get("created") ?? "");
    const item = itemFromToken(matter.fields.get("item") ?? "", items);
    if (isNotice(matter.fields.get("kind") ?? "", title)) {
      if (when !== undefined && /revived/i.test(title)) {
        into.push({
          kind: TIMELINE_KINDS.revival,
          epoch: when.epoch,
          offsetMinutes: when.offsetMinutes,
          itemId: item?.id ?? null,
          decisionId: null,
          title: null,
        });
      } else if (when !== undefined && /usage limit/i.test(title)) {
        into.push({
          kind: TIMELINE_KINDS.usageLimit,
          epoch: when.epoch,
          offsetMinutes: when.offsetMinutes,
          itemId: item?.id ?? null,
          decisionId: null,
          title: null,
        });
      }
      continue;
    }
    const id = textOrNull(matter.fields.get("id")) ?? fileId(decision.name);
    if (id === null) continue;
    if (when !== undefined) {
      into.push({
        kind: TIMELINE_KINDS.decisionParked,
        epoch: when.epoch,
        offsetMinutes: when.offsetMinutes,
        itemId: item?.id ?? null,
        decisionId: id,
        title: textOrNull(title),
      });
    }
    const answered = parseStamp(matter.fields.get("answered") ?? "");
    if (answered !== undefined) {
      into.push({
        kind: TIMELINE_KINDS.decisionAnswered,
        epoch: answered.epoch,
        offsetMinutes: answered.offsetMinutes,
        itemId: item?.id ?? null,
        decisionId: id,
        title: textOrNull(title),
      });
    }
  }
};

const fromWorkers = (workers: TimelineRecords["workers"], items: ReturnType<typeof itemIndex>, into: Draft[]): void => {
  for (const worker of workers) {
    const itemId = items.byId.get(worker.itemId)?.id ?? worker.itemId;
    for (const line of linesOf(worker.text)) {
      const started = /^started=(.*)$/.exec(line);
      const ended = /^ended=(.*)$/.exec(line);
      const when = parseStamp((started ?? ended)?.[1] ?? "");
      if (when === undefined) continue;
      const kind = started !== null ? TIMELINE_KINDS.helperJoined : TIMELINE_KINDS.helperEnded;
      into.push({ kind, epoch: when.epoch, offsetMinutes: when.offsetMinutes, itemId, decisionId: null, title: null });
    }
  }
};

const STARTED_LINE = "- Started:";
const ENDED_LINE = "- Ended:";

/** A morning page's `- Started:` or `- Ended:` line as the shift's start or clock-out. */
const morningMoment = (line: string): Draft | undefined => {
  const trimmed = line.trim();
  const started = trimmed.startsWith(STARTED_LINE);
  if (!started && !trimmed.startsWith(ENDED_LINE)) return undefined;
  const when = stampIn(trimmed.slice(started ? STARTED_LINE.length : ENDED_LINE.length));
  if (when === undefined) return undefined;
  return { kind: started ? TIMELINE_KINDS.start : TIMELINE_KINDS.clockOut, epoch: when.epoch, offsetMinutes: when.offsetMinutes, ...none };
};

const fromMornings = (mornings: readonly string[], into: Draft[]): void => {
  for (const morning of mornings) {
    for (const line of linesOf(morning)) {
      const moment = morningMoment(line);
      if (moment !== undefined) into.push(moment);
    }
  }
};

const fromEnded = (text: string | null, into: Draft[]): void => {
  for (const line of linesOf(text)) {
    const epoch = epochOf(/^endedAt=(\d+)$/.exec(line.trim())?.[1]);
    if (epoch === undefined) continue;
    into.push({ kind: TIMELINE_KINDS.clockOut, epoch, offsetMinutes: null, ...none });
  }
};

const subjectOf = (item: Draft): string => {
  if (ITEM_KINDS.has(item.kind)) return item.itemId ?? "";
  if (DECISION_KINDS.has(item.kind)) return item.decisionId ?? "";
  return "";
};

const merge = (left: Draft, right: Draft): Draft => ({
  kind: left.kind,
  epoch: Math.min(left.epoch, right.epoch),
  offsetMinutes: left.offsetMinutes ?? right.offsetMinutes,
  itemId: left.itemId ?? right.itemId,
  decisionId: left.decisionId ?? right.decisionId,
  title: left.title ?? right.title,
});

/** One fact recorded in more than one file becomes one draft. */
const collapse = (drafts: readonly Draft[]): Draft[] => {
  const kept = new Map<string, Draft>();
  for (const item of drafts) {
    const subject = subjectOf(item);
    const bucket = SAME_MINUTE.has(item.kind) ? Math.floor(item.epoch / 60) : item.epoch;
    const key = `${item.kind}\0${subject}\0${String(bucket)}`;
    const existing = kept.get(key);
    kept.set(key, existing === undefined ? item : merge(existing, item));
  }
  return [...kept.values()];
};

const eventId = (item: Draft): string => `${item.kind}:${subjectOf(item)}:${String(item.epoch)}`;

const titleOf = (item: Draft, items: ReturnType<typeof itemIndex>): string | null => {
  if (ITEM_KINDS.has(item.kind) && item.itemId !== null) return items.byId.get(item.itemId)?.title ?? item.title;
  return item.title;
};

/**
 * The shift's records in the order they happened. Two files that record the same fact in the same
 * minute contribute one event, at the earliest time they name.
 */
export const buildTimeline = (records: TimelineRecords): TimelineEvent[] => {
  const items = itemIndex(records.punchList);
  const drafts: Draft[] = [];
  fromShiftLog(records.shiftLog, items, drafts);
  fromMarks(records.marks, items, drafts);
  fromPauses(records.pauses, drafts);
  fromResumes(records.resumes, drafts);
  for (const receipt of records.receipts) fromSessions(receipt.name, receipt.markdown, true, items, drafts);
  for (const ledger of records.ledgers) fromSessions(ledger.name, ledger.text, false, items, drafts);
  fromDecisions(records.decisions, items, drafts);
  fromWorkers(records.workers, items, drafts);
  fromMornings(records.mornings, drafts);
  fromEnded(records.ended, drafts);

  const offset = drafts.find((item) => item.offsetMinutes !== null)?.offsetMinutes ?? 0;
  return collapse(drafts)
    .sort((left, right) => {
      if (left.epoch !== right.epoch) return left.epoch - right.epoch;
      const rank = KIND_RANK[left.kind] - KIND_RANK[right.kind];
      if (rank !== 0) return rank;
      const leftNumber = left.itemId === null ? Number.MAX_SAFE_INTEGER : (items.byId.get(left.itemId)?.number ?? Number.MAX_SAFE_INTEGER);
      const rightNumber = right.itemId === null ? Number.MAX_SAFE_INTEGER : (items.byId.get(right.itemId)?.number ?? Number.MAX_SAFE_INTEGER);
      if (leftNumber !== rightNumber) return leftNumber - rightNumber;
      return compareText(eventId(left), eventId(right));
    })
    .map((item) => ({
      id: eventId(item),
      kind: item.kind,
      at: formatAt(item.epoch, item.offsetMinutes ?? offset),
      itemId: item.itemId,
      decisionId: item.decisionId,
      title: titleOf(item, items),
    }));
};
