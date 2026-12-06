import type { Decision, ItemState, Plan, PlanItem, ReviewSeat, Seat, WorkerDefaults, WorkerSeat } from "../../../contracts/plans.js";
import { ITEM_STATES } from "../../../contracts/plans.js";
import { parseSeat } from "./commands.js";

const PLAN_TITLE = /^#\s+Punch List\s*(?:\u2014|\u2013|-|:)\s*(.*?)\s*$/;
const ITEM_LINE = /^- \[([ xX-])\]\s+(.*?)\s*<!--\s*id:\s*([a-z0-9]+)\s*-->\s*$/;
const ITEMS_HEADING = /^## Items[ \t]*$/;
const NEXT_HEADING = /^## /;

const stateOf = (mark: string): ItemState => {
  if (mark === "x" || mark === "X") return ITEM_STATES.ticked;
  if (mark === "-") return ITEM_STATES.stopped;
  return ITEM_STATES.open;
};

const titleOf = (raw: string): string => {
  const bold = /^\*\*(.*)\*\*$/.exec(raw.trim());
  return (bold?.[1] ?? raw).trim();
};

const asSeat = (spec: string): Seat | null => {
  const parsed = parseSeat(spec);
  if (parsed === undefined || parsed === "none") return null;
  return parsed;
};

const asReview = (spec: string): ReviewSeat | null => {
  const parsed = parseSeat(spec);
  if (parsed === undefined) return null;
  return parsed;
};

const asFallback = (spec: string): Seat[] => {
  const seats: Seat[] = [];
  for (const part of spec.replace(/ then /g, ";").split(";")) {
    const seat = asSeat(part);
    if (seat !== null) seats.push(seat);
  }
  return seats;
};

/** A decision whose kind is notice, or whose title still uses the older `[notice]` form. */
export const isNotice = (kind: string, title: string): boolean => kind === "notice" || title.startsWith("[notice]");

/** The id at the end of a receipt file name, after the last hyphen. */
export const receiptItemId = (fileName: string): string | null => {
  const base = fileName.replace(/\.md$/, "");
  const hyphen = base.lastIndexOf("-");
  if (hyphen < 0 || hyphen === base.length - 1) return null;
  const id = base.slice(hyphen + 1);
  return /^[a-z0-9]+$/.test(id) ? id : null;
};

interface DraftItem {
  id: string;
  title: string;
  state: ItemState;
  worker: Seat | null;
  review: ReviewSeat | null;
  fallback: Seat[];
}

const parseItems = (text: string): PlanItem[] => {
  const items: PlanItem[] = [];
  let inItems = false;
  let current: DraftItem | undefined;
  const finish = (): void => {
    if (current === undefined) return;
    items.push({ ...current, fallback: current.fallback });
    current = undefined;
  };
  for (const line of text.split(/\r?\n/)) {
    if (!inItems) {
      if (ITEMS_HEADING.test(line)) inItems = true;
      continue;
    }
    if (NEXT_HEADING.test(line) && !ITEMS_HEADING.test(line)) {
      finish();
      break;
    }
    const box = ITEM_LINE.exec(line);
    if (box?.[1] !== undefined && box[2] !== undefined && box[3] !== undefined) {
      finish();
      current = { id: box[3], title: titleOf(box[2]), state: stateOf(box[1]), worker: null, review: null, fallback: [] };
      continue;
    }
    if (current === undefined) continue;
    if (line !== "" && !/^\s/.test(line)) {
      finish();
      continue;
    }
    const worker = /^\s*- Worker:\s*(.*)$/.exec(line);
    if (worker?.[1] !== undefined) {
      current.worker = asSeat(worker[1]);
      continue;
    }
    const review = /^\s*- Review:\s*(.*)$/.exec(line);
    if (review?.[1] !== undefined) {
      current.review = asReview(review[1]);
      continue;
    }
    const fallback = /^\s*- Fallback:\s*(.*)$/.exec(line);
    if (fallback?.[1] !== undefined) current.fallback = asFallback(fallback[1]);
  }
  finish();
  return items;
};

const planName = (text: string, key: string): string => {
  const first = text.split(/\r?\n/, 1)[0] ?? "";
  const match = PLAN_TITLE.exec(first);
  const name = match?.[1]?.trim() ?? "";
  return name === "" ? key : name;
};

/** One plan file, plus the text of its record when the project has one. */
export const parsePlan = (key: string, markdown: string, record: string | null): Plan => {
  const marker = markdown.search(/^## Items[ \t]*$/m);
  return {
    key,
    name: planName(markdown, key),
    contract: marker === -1 ? markdown : markdown.slice(0, marker),
    items: parseItems(markdown),
    record,
  };
};

const field = (fields: Readonly<Record<string, string>>, key: string): string => fields[key] ?? "";

/** One decision file. `path` is relative to `.nightshift`, with forward slashes. */
export const parseDecision = (path: string, markdown: string): Decision | undefined => {
  const text = markdown.replace(/\r\n/g, "\n");
  if (!text.startsWith("---\n")) return undefined;
  const end = text.indexOf("\n---\n", 4);
  if (end < 0) return undefined;
  const fields: Record<string, string> = {};
  for (const line of text.slice(4, end).split("\n")) {
    const match = /^([A-Za-z]+):\s*(.*)$/.exec(line);
    const key = match?.[1];
    if (key !== undefined) fields[key] = match?.[2] ?? "";
  }
  const id = field(fields, "id");
  if (!/^[a-z0-9]+$/.test(id)) return undefined;
  const body = text.slice(end + "\n---\n".length);
  const lines = body.split("\n");
  const headingAt = lines.findIndex((line) => /^#\s+/.test(line));
  const title = headingAt === -1 ? id : lines[headingAt]?.replace(/^#\s+/, "").trim() || id;
  const kind = field(fields, "kind") || "decision";
  return {
    id,
    title,
    kind,
    status: field(fields, "status"),
    run: field(fields, "run"),
    item: field(fields, "item"),
    by: field(fields, "by"),
    created: field(fields, "created"),
    answered: field(fields, "answered"),
    notice: isNotice(kind, title),
    text: lines.slice(headingAt + 1).join("\n").trim(),
    path,
    receipt: null,
  };
};

export interface ReceiptRef {
  readonly itemId: string;
  readonly path: string;
}

/** The receipt whose file names the decision's item and whose path is that run's. */
export const linkReceipt = (decision: Decision, receipts: readonly ReceiptRef[]): string | null => {
  if (decision.run === "" || decision.item === "") return null;
  const run = `/runs/${decision.run}/`;
  const matches = receipts
    .filter((receipt) => receipt.itemId === decision.item && receipt.path.includes(run))
    .map((receipt) => receipt.path)
    .sort();
  const live = matches.find((path) => !path.includes("/archive/"));
  return live ?? matches[0] ?? null;
};

export const withReceipt = (decision: Decision, receipt: string | null): Decision => ({ ...decision, receipt });

const stringField = (value: unknown, key: string): string => {
  if (typeof value !== "object" || value === null || !(key in value)) return "";
  const fieldValue = (value as Record<string, unknown>)[key];
  return typeof fieldValue === "string" ? fieldValue : "";
};

const workerSeat = (value: unknown): WorkerSeat => ({
  host: stringField(value, "host"),
  model: stringField(value, "model"),
  effort: stringField(value, "effort"),
});

/** The three roles `rules.json` holds. A missing file is three empty seats. */
export const parseWorkers = (text: string | undefined): WorkerDefaults => {
  const empty = workerSeat(undefined);
  if (text === undefined || text === "") return { coordinator: empty, helper: empty, reviewer: empty };
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    return { coordinator: empty, helper: empty, reviewer: empty };
  }
  const workers = typeof parsed === "object" && parsed !== null ? (parsed as Record<string, unknown>).workers : undefined;
  const roles = typeof workers === "object" && workers !== null ? (workers as Record<string, unknown>) : {};
  return {
    coordinator: workerSeat(roles.coordinator),
    helper: workerSeat(roles.helper),
    reviewer: workerSeat(roles.reviewer),
  };
};
