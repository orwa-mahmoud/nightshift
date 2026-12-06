import type {
  EvidenceLink,
  ItemState,
  ReceiptLink,
  RunDetail,
  RunItem,
  RunModel,
  RunPlace,
  RunRole,
  RunState,
  RunSummary,
  RunTime,
  ShiftLog,
  MessageSender,
  MessageThread,
  RunMessage,
  SnagLog,
  TokenCount,
} from "../../../contracts/runs.js";
import { EVIDENCE_KINDS, ITEM_STATES, MESSAGE_SENDERS, RUN_STATES } from "../../../contracts/runs.js";
import { evidenceFileId, helperNameParts } from "./ids.js";
import { compareText } from "../text.js";

export const EMPTY_TOKENS: TokenCount = { input: 0, cacheWrite: 0, cacheRead: 0, output: 0, reasoning: 0 };

const ITEM_LINE = /^- \[([ xX-])\] \*\*(\d+)\. (.+?)\*\*(?: <!-- id: ([a-z0-9]+) -->)?\s*$/;
const RECEIPT_ITEM = /-([a-z0-9]+)$/;
const SESSION_LINE = /^(\S+)\s+(\d+)\s+(\d+)\s+(\d+)\s+/;
const PAUSED = /\bpaused=(\d+)\b/;
const SESSION_RUN = /\brun=(\S+)/;

export interface RunMarkers {
  readonly stop: boolean;
  readonly ended: boolean;
  readonly armed: boolean;
}

export interface RawReceipt {
  readonly id: string;
  readonly path: string;
  readonly markdown: string;
}

export interface RawEvidenceFile {
  readonly runRelative: string;
  readonly path: string;
}

/** One run folder, as read from disk, before it is turned into the API shape. */
export interface RawRun {
  readonly id: string;
  readonly place: RunPlace;
  readonly filedOn: string | null;
  readonly role: RunRole;
  readonly parentId: string | null;
  readonly itemId: string | null;
  readonly punchList: string | null;
  readonly segments: string | null;
  readonly workerResult: string | null;
  readonly receipts: readonly RawReceipt[];
  readonly findings: string | null;
  readonly findingsPath: string | null;
  readonly evidenceFiles: readonly RawEvidenceFile[];
  readonly snagText: string | null;
  readonly snagPath: string | null;
  readonly messagesText: string | null;
  readonly messagesPath: string | null;
  readonly shiftLogText: string | null;
  readonly shiftLogPath: string | null;
  readonly markers: RunMarkers;
  /** The name `ns --run` takes for this run: the shift's folder, or `<shift>-<role>-<item>` for a helper. */
  readonly runName: string;
  /** The receipts its sessions are written in: its own for a shift, its shift's for a helper. */
  readonly sessionMarkdowns: readonly string[];
}

const addTokens = (left: TokenCount, right: TokenCount): TokenCount => ({
  input: left.input + right.input,
  cacheWrite: left.cacheWrite + right.cacheWrite,
  cacheRead: left.cacheRead + right.cacheRead,
  output: left.output + right.output,
  reasoning: left.reasoning + right.reasoning,
});

const tokenFields = (field: string): TokenCount => {
  const totals: { -readonly [K in keyof TokenCount]: TokenCount[K] } = { ...EMPTY_TOKENS };
  if (field === "") return totals;
  for (const part of field.split(",")) {
    const eq = part.indexOf("=");
    if (eq < 0) continue;
    const value = Number(part.slice(eq + 1));
    if (!Number.isInteger(value) || value < 0) continue;
    const key = part.slice(0, eq);
    if (key === "input") totals.input = value;
    else if (key === "cache_write") totals.cacheWrite = value;
    else if (key === "cache_read") totals.cacheRead = value;
    else if (key === "output") totals.output = value;
    else if (key === "reasoning") totals.reasoning = value;
  }
  return totals;
};

const spent = (current: TokenCount, start: TokenCount): TokenCount => ({
  input: Math.max(0, current.input - start.input),
  cacheWrite: Math.max(0, current.cacheWrite - start.cacheWrite),
  cacheRead: Math.max(0, current.cacheRead - start.cacheRead),
  output: Math.max(0, current.output - start.output),
  reasoning: Math.max(0, current.reasoning - start.reasoning),
});

/** A segment contributes what it spent after its start line. The model is the host and model columns. */
export const parseSegments = (text: string | null): { tokens: TokenCount; models: readonly RunModel[] } => {
  if (text === null || text.trim() === "") return { tokens: EMPTY_TOKENS, models: [] };
  let tokens = EMPTY_TOKENS;
  const models: RunModel[] = [];
  const seen = new Set<string>();
  for (const line of text.split(/\r?\n/)) {
    if (line === "") continue;
    const columns = line.split("\t");
    const host = columns[1] ?? "";
    const model = columns[2] ?? "";
    tokens = addTokens(tokens, spent(tokenFields(columns[6] ?? ""), tokenFields(columns[5] ?? "")));
    if (host === "" || model === "") continue;
    const key = `${host}\0${model}`;
    if (seen.has(key)) continue;
    seen.add(key);
    models.push({ host, model });
  }
  return { tokens, models };
};

const workerModel = (text: string | null): readonly RunModel[] => {
  if (text === null) return [];
  let host = "";
  let model = "";
  for (const line of text.split(/\r?\n/)) {
    const eq = line.indexOf("=");
    if (eq < 0) continue;
    const key = line.slice(0, eq);
    const value = line.slice(eq + 1).trim();
    if (key === "host") host = value;
    else if (key === "model") model = value;
  }
  return host === "" || model === "" ? [] : [{ host, model }];
};

const itemState = (mark: string): ItemState => {
  if (mark === "x" || mark === "X") return ITEM_STATES.ticked;
  if (mark === "-") return ITEM_STATES.stopped;
  return ITEM_STATES.open;
};

export const parseItems = (markdown: string | null): RunItem[] => {
  if (markdown === null) return [];
  const items: RunItem[] = [];
  for (const line of markdown.split(/\r?\n/)) {
    const match = ITEM_LINE.exec(line);
    if (match?.[1] === undefined || match[2] === undefined || match[3] === undefined) continue;
    const number = Number(match[2]);
    if (!Number.isInteger(number)) continue;
    items.push({
      number,
      id: match[4] ?? String(number),
      title: match[3],
      state: itemState(match[1]),
      receiptId: null,
    });
  }
  return items;
};

const punchTitle = (markdown: string | null): string | null => {
  if (markdown === null) return null;
  const heading = markdown.split(/\r?\n/).find((line) => line.startsWith("# "));
  if (heading === undefined) return null;
  const text = heading.slice(2).trim();
  const marker = "Punch List — ";
  return text.startsWith(marker) ? text.slice(marker.length) : text;
};

/** `Filed: <label>; <path>`: where the snag log went when its shift was filed. */
const filedPointer = (line: string): NonNullable<SnagLog["filed"]> | undefined => {
  if (!line.startsWith("Filed:")) return undefined;
  const rest = line.slice("Filed:".length);
  const separator = rest.indexOf(";", rest.length - rest.trimStart().length + 1);
  if (separator === -1) return undefined;
  const label = rest.slice(0, separator).trim();
  const path = rest.slice(separator + 1).trim();
  return label === "" || path === "" ? undefined : { label, path };
};

/** The shift a run belongs to: a helper's parent, or the run itself. */
const shiftNameOf = (runName: string): string => helperNameParts(runName)?.parent ?? runName;

/**
 * Working time is the fourth field of a session-data line; paused is the `paused=` field on it. A
 * shift counts every session in its receipts, its helpers' included; a helper counts the sessions
 * whose `run=` field names it.
 */
export const parseSessionTime = (markdowns: readonly string[], runName: string, shiftName: string): RunTime => {
  let workingSeconds = 0;
  let pausedSeconds = 0;
  for (const markdown of markdowns) {
    const start = markdown.indexOf("<!-- session-data");
    if (start < 0) continue;
    const end = markdown.indexOf("-->", start);
    const block = markdown.slice(start, end < 0 ? undefined : end);
    for (const line of block.split(/\r?\n/)) {
      const match = SESSION_LINE.exec(line.trim());
      if (match?.[4] === undefined) continue;
      if (runName !== shiftName && SESSION_RUN.exec(line)?.[1] !== runName) continue;
      workingSeconds += Number(match[4]);
      const paused = PAUSED.exec(line);
      if (paused?.[1] !== undefined) pausedSeconds += Number(paused[1]);
    }
  }
  return { workingSeconds, pausedSeconds };
};

export const parseSnags = (text: string | null, path: string | null): SnagLog | null => {
  if (text === null || path === null) return null;
  const divided = text.split(/\r?\n---\r?\n/);
  const body = divided.length > 1 ? divided.slice(1).join("\n---\n") : text;
  const entries: { text: string }[] = [];
  let filed: SnagLog["filed"] = null;
  for (const line of body.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (trimmed.startsWith("- ")) entries.push({ text: trimmed.slice(2) });
    filed = filedPointer(trimmed) ?? filed;
  }
  return { path, entries, filed };
};

const MESSAGE_HEADING = /^##\s+(Owner|Worker)\s+·\s(.+)$/;
const SENDER_OF: Readonly<Record<string, MessageSender>> = { Owner: MESSAGE_SENDERS.owner, Worker: MESSAGE_SENDERS.worker };

/** A run's `inbox/messages.md`: each `## Owner · <time>` or `## Worker · <time>` section, in order. */
export const parseMessages = (text: string | null, path: string | null): MessageThread | null => {
  if (text === null || path === null) return null;
  const messages: RunMessage[] = [];
  let current: { from: MessageSender; time: string; lines: string[] } | null = null;
  const close = () => {
    if (current !== null) messages.push({ from: current.from, time: current.time, text: current.lines.join("\n").trim() });
  };
  for (const line of text.split(/\r?\n/)) {
    const heading = MESSAGE_HEADING.exec(line);
    const sender = heading?.[1] === undefined ? undefined : SENDER_OF[heading[1]];
    if (sender !== undefined && heading?.[2] !== undefined) {
      close();
      current = { from: sender, time: heading[2].trim(), lines: [] };
    } else current?.lines.push(line);
  }
  close();
  return { path, messages };
};

export const parseShiftLog = (text: string | null, path: string | null): ShiftLog | null => {
  if (text === null || path === null) return null;
  const lines: string[] = [];
  for (const line of text.split(/\r?\n/)) {
    if (line.trim() === "" || line.startsWith("# ")) continue;
    lines.push(line);
  }
  return { path, lines };
};

export const findingRecord = (text: string, id: string): Readonly<Record<string, unknown>> | undefined => {
  for (const line of text.split(/\r?\n/)) {
    if (line.trim() === "") continue;
    try {
      const parsed: unknown = JSON.parse(line);
      if (typeof parsed !== "object" || parsed === null || !("id" in parsed) || parsed.id !== id) continue;
      return parsed;
    } catch {
      continue;
    }
  }
  return undefined;
};

/**
 * Stop, then ended, then armed, matching `ns status`. A filed run no longer has the armed marker;
 * the archive folder is what says it ended.
 */
export const runStateOf = (markers: RunMarkers, place: RunPlace): RunState => {
  if (markers.stop) return RUN_STATES.stopped;
  if (markers.ended) return RUN_STATES.ended;
  if (markers.armed) return RUN_STATES.armed;
  if (place === "filed") return RUN_STATES.ended;
  return RUN_STATES.notArmed;
};

const linkItems = (items: readonly RunItem[], receipts: readonly RawReceipt[]): { items: RunItem[]; links: ReceiptLink[] } => {
  const known = new Set(items.map((item) => item.id));
  const receiptFor = new Map<string, string>();
  const links: ReceiptLink[] = [];
  for (const receipt of receipts) {
    const suffix = RECEIPT_ITEM.exec(receipt.id);
    const itemId = suffix?.[1] !== undefined && known.has(suffix[1]) ? suffix[1] : null;
    if (itemId !== null && !receiptFor.has(itemId)) receiptFor.set(itemId, receipt.id);
    links.push({ id: receipt.id, itemId, path: receipt.path });
  }
  return {
    items: items.map((item) => ({ ...item, receiptId: receiptFor.get(item.id) ?? null })),
    links,
  };
};

const findingLinks = (text: string | null, path: string | null): EvidenceLink[] => {
  if (text === null || path === null) return [];
  const links: EvidenceLink[] = [];
  for (const line of text.split(/\r?\n/)) {
    if (line.trim() === "") continue;
    try {
      const parsed: unknown = JSON.parse(line);
      if (typeof parsed !== "object" || parsed === null || !("id" in parsed) || typeof parsed.id !== "string") continue;
      links.push({ id: parsed.id, path, kind: EVIDENCE_KINDS.finding });
    } catch {
      continue;
    }
  }
  return links;
};

export const assembleRun = (raw: RawRun): RunDetail => {
  const parsedItems = parseItems(raw.punchList);
  const linked = linkItems(parsedItems, raw.receipts);
  const usage = parseSegments(raw.segments);
  const models = usage.models.length > 0 ? usage.models : workerModel(raw.workerResult);
  const openItem = linked.items.find((item) => item.state === ITEM_STATES.open);
  const evidence = [
    ...findingLinks(raw.findings, raw.findingsPath),
    ...raw.evidenceFiles.map((file) => ({ id: evidenceFileId(file.runRelative), path: file.path, kind: EVIDENCE_KINDS.file })),
  ].sort((left, right) => compareText(left.id, right.id));
  return {
    id: raw.id,
    place: raw.place,
    filedOn: raw.filedOn,
    role: raw.role,
    parentId: raw.parentId,
    itemId: raw.itemId,
    state: runStateOf(raw.markers, raw.place),
    title: punchTitle(raw.punchList) ?? raw.itemId ?? raw.id,
    open: linked.items.filter((item) => item.state === ITEM_STATES.open).length,
    ticked: linked.items.filter((item) => item.state === ITEM_STATES.ticked).length,
    stopped: linked.items.filter((item) => item.state === ITEM_STATES.stopped).length,
    openItemId: openItem?.id ?? null,
    tokens: usage.tokens,
    models,
    time: parseSessionTime(raw.sessionMarkdowns, raw.runName, shiftNameOf(raw.runName)),
    items: linked.items,
    receipts: [...linked.links].sort((left, right) => compareText(left.id, right.id)),
    evidence,
    snags: parseSnags(raw.snagText, raw.snagPath),
    messages: parseMessages(raw.messagesText, raw.messagesPath),
    shiftLog: parseShiftLog(raw.shiftLogText, raw.shiftLogPath),
    helpers: [],
  };
};

export const toSummary = (run: RunDetail): RunSummary => ({
  id: run.id,
  place: run.place,
  filedOn: run.filedOn,
  role: run.role,
  parentId: run.parentId,
  itemId: run.itemId,
  state: run.state,
  title: run.title,
  open: run.open,
  ticked: run.ticked,
  stopped: run.stopped,
  openItemId: run.openItemId,
  tokens: run.tokens,
  models: run.models,
  time: run.time,
});

/** Give each helper its item's title, and hang those helpers off the shift they belong to. */
export const finishRuns = (runs: readonly RunDetail[]): readonly RunDetail[] => {
  const titled = runs.map((run) => {
    if (run.parentId === null || run.itemId === null) return run;
    const parent = runs.find((candidate) => candidate.id === run.parentId);
    const item = parent?.items.find((candidate) => candidate.id === run.itemId);
    return item === undefined ? run : { ...run, title: item.title };
  });
  const sorted = [...titled].sort((left, right) => compareText(left.id, right.id));
  return sorted.map((run) => ({
    ...run,
    helpers: sorted.filter((candidate) => candidate.parentId === run.id).map(toSummary),
  }));
};
