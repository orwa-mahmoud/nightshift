import type { Decision, ItemState, Plan, PlanItem, ReviewSeat, Seat, WorkerDefaults, WorkerSeat } from "../../../contracts/plans.js";
import { ITEM_STATES } from "../../../contracts/plans.js";
import { parseSeat } from "./commands.js";
import { compareText, textOrNull } from "../text.js";

const PLAN_TITLE = /^#\s+Punch List\s*[\u2014\u2013:-](.*)$/;
const ITEM_BOX = /^- \[([ xX-])\]\s/;
const ITEM_ID_COMMENT = /^<!--\s*id:\s*([a-z0-9]+)\s*-->\s*$/;
const ITEM_FIELD = /^\s*- (Worker|Review|Fallback):(.*)$/;
const ITEMS_HEADING = /^## Items[ \t]*$/;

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
  for (const part of spec.replaceAll(" then ", ";").split(";")) {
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

/** An item's box line: `- [ ] Title <!-- id: abcd -->`, its id comment last. */
const itemLineOf = (line: string): { mark: string; title: string; id: string } | undefined => {
  const box = ITEM_BOX.exec(line);
  const mark = box?.[1];
  if (box === null || mark === undefined) return undefined;
  const at = line.lastIndexOf("<!--");
  if (at < box[0].length) return undefined;
  const id = ITEM_ID_COMMENT.exec(line.slice(at))?.[1];
  return id === undefined ? undefined : { mark, title: titleOf(line.slice(box[0].length, at)), id };
};

/** Sets the seat a `- Worker:`, `- Review:` or `- Fallback:` line names; any other line changes nothing. */
const applyField = (item: DraftItem, line: string): void => {
  const match = ITEM_FIELD.exec(line);
  const value = match?.[2]?.trimStart();
  if (value === undefined) return;
  if (match?.[1] === "Worker") item.worker = asSeat(value);
  else if (match?.[1] === "Review") item.review = asReview(value);
  else item.fallback = asFallback(value);
};

/** The lines under `## Items`, up to the next section. */
const itemsSection = (text: string): string[] => {
  const lines = text.split(/\r?\n/);
  const start = lines.findIndex((line) => ITEMS_HEADING.test(line));
  if (start === -1) return [];
  const rest = lines.slice(start + 1);
  const end = rest.findIndex((line) => line.startsWith("## ") && !ITEMS_HEADING.test(line));
  return end === -1 ? rest : rest.slice(0, end);
};

const parseItems = (text: string): PlanItem[] => {
  const items: PlanItem[] = [];
  let current: DraftItem | undefined;
  for (const line of itemsSection(text)) {
    const box = itemLineOf(line);
    if (box !== undefined) {
      if (current !== undefined) items.push({ ...current });
      current = { id: box.id, title: box.title, state: stateOf(box.mark), worker: null, review: null, fallback: [] };
    } else if (current !== undefined && line !== "" && !/^\s/.test(line)) {
      items.push({ ...current });
      current = undefined;
    } else if (current !== undefined) {
      applyField(current, line);
    }
  }
  if (current !== undefined) items.push({ ...current });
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
  const text = markdown.replaceAll("\r\n", "\n");
  if (!text.startsWith("---\n")) return undefined;
  const end = text.indexOf("\n---\n", 4);
  if (end < 0) return undefined;
  const fields: Record<string, string> = {};
  for (const line of text.slice(4, end).split("\n")) {
    const match = /^([A-Za-z]+):(.*)$/.exec(line);
    const key = match?.[1];
    if (key !== undefined) fields[key] = match?.[2]?.trimStart() ?? "";
  }
  const id = field(fields, "id");
  if (!/^[a-z0-9]+$/.test(id)) return undefined;
  const body = text.slice(end + "\n---\n".length);
  const lines = body.split("\n");
  const headingAt = lines.findIndex((line) => /^#\s+/.test(line));
  const title = headingAt === -1 ? id : textOrNull(lines[headingAt]?.replace(/^#\s+/, "").trim()) ?? id;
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
    .sort(compareText);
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
