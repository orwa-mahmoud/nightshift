import type { PauseTotal, UsageTotals } from "../../../contracts/history.js";
import { EMPTY_USAGE } from "../../../contracts/history.js";

/** One session line from a receipt ledger. Null is a figure the line left out. */
export interface SessionSpend {
  readonly run: string | null;
  readonly host: string | null;
  readonly model: string | null;
  readonly checkpoint: string | null;
  /** When the session started and ended, in epoch seconds. */
  readonly startedAt: number | null;
  readonly endedAt: number | null;
  readonly workingSeconds: number | null;
  readonly pausedSeconds: number | null;
  readonly pauseReason: string | null;
  readonly input: number | null;
  readonly cacheWrite: number | null;
  readonly cacheRead: number | null;
  readonly output: number | null;
  readonly reasoning: number | null;
}

const POSITIONAL = 7;

/** The runtime's own encoding for a value that rides in one session field. */
const decode = (value: string): string => value.replaceAll("%20", " ").replaceAll("%09", "\t").replaceAll("%25", "%");

/** A count the line reports. `-` and `off` are unreported, not zero. */
const count = (value: string | undefined): number | null => {
  if (value === undefined || !/^\d+$/.test(value)) return null;
  const parsed = Number(value);
  return Number.isSafeInteger(parsed) ? parsed : null;
};

const extrasOf = (fields: readonly string[]): Map<string, string> => {
  const extras = new Map<string, string>();
  for (const field of fields) {
    const at = field.indexOf("=");
    if (at <= 0) continue;
    extras.set(field.slice(0, at), decode(field.slice(at + 1)));
  }
  return extras;
};

/**
 * A session that names one host and model is attributed to that model. A session that names
 * several keeps the whole host string as its model key, so its tokens stay one figure.
 */
const hostAndModel = (value: string | undefined): { host: string | null; model: string | null } => {
  if (value === undefined || value === "") return { host: null, model: null };
  const parts = value.split("+").filter((part) => part !== "");
  const only = parts.length === 1 ? parts[0] : undefined;
  if (only === undefined) return { host: null, model: value };
  const slash = only.indexOf("/");
  if (slash <= 0 || slash === only.length - 1) return { host: null, model: only };
  return { host: only.slice(0, slash), model: only.slice(slash + 1) };
};

/** One session-data line, or nothing when the line is not one. */
export const parseSessionLine = (line: string): SessionSpend | undefined => {
  const fields = line.trim().split(/[ \t]+/);
  if (fields.length < POSITIONAL) return undefined;
  const ended = fields[6];
  if (ended === undefined || ended === "") return undefined;
  const extras = extrasOf(fields.slice(POSITIONAL));
  const host = hostAndModel(extras.get("host"));
  return {
    run: extras.get("run") ?? null,
    host: host.host,
    model: host.model,
    checkpoint: extras.get("checkpoint") ?? null,
    startedAt: count(fields[1]),
    endedAt: count(fields[2]),
    workingSeconds: count(fields[3]),
    pausedSeconds: count(extras.get("paused")),
    pauseReason: extras.get("why") ?? null,
    input: count(fields[4]),
    cacheWrite: count(extras.get("cw")),
    cacheRead: count(extras.get("cr")),
    output: count(fields[5]),
    reasoning: count(extras.get("rea")),
  };
};

/**
 * Lines the receipt's session block carries. The block is the runtime's ledger copied into the
 * file; narrative comments outside it are not measurements.
 */
export const sessionLinesFromReceipt = (text: string): string[] => {
  const lines: string[] = [];
  let inside = false;
  for (const raw of text.split(/\r?\n/)) {
    if (!inside) {
      if (raw.includes("<!-- session-data")) inside = true;
      continue;
    }
    if (raw.includes("-->")) break;
    const line = raw.trim();
    if (line !== "") lines.push(line);
  }
  return lines;
};

/** Lines of an item-sessions ledger. A label row the pending file keeps does not parse as one. */
export const sessionLinesFromLedger = (text: string): string[] =>
  text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line !== "");

/**
 * The same checkpoint written twice is one session: the later line is the one the runtime kept.
 * A line with no checkpoint is its own session.
 */
export const dedupeSessions = (lines: readonly string[]): SessionSpend[] => {
  const plain: SessionSpend[] = [];
  const order: string[] = [];
  const byCheckpoint = new Map<string, SessionSpend>();
  for (const line of lines) {
    const session = parseSessionLine(line);
    if (session === undefined) continue;
    if (session.checkpoint === null) {
      plain.push(session);
      continue;
    }
    if (!byCheckpoint.has(session.checkpoint)) order.push(session.checkpoint);
    byCheckpoint.set(session.checkpoint, session);
  }
  return [...plain, ...order.map((checkpoint) => byCheckpoint.get(checkpoint)).filter((session) => session !== undefined)];
};

const addCount = (left: number | null, right: number | null): number | null =>
  left === null && right === null ? null : (left ?? 0) + (right ?? 0);

const mergePauses = (left: readonly PauseTotal[], right: readonly PauseTotal[]): PauseTotal[] => {
  const seconds = new Map<string, number>();
  for (const pause of [...left, ...right]) seconds.set(pause.reason, (seconds.get(pause.reason) ?? 0) + pause.seconds);
  return [...seconds.entries()].sort(([leftReason], [rightReason]) => leftReason.localeCompare(rightReason)).map(([reason, total]) => ({
    reason,
    seconds: total,
  }));
};

export const addUsage = (left: UsageTotals, right: UsageTotals): UsageTotals => ({
  workingSeconds: addCount(left.workingSeconds, right.workingSeconds),
  pausedSeconds: addCount(left.pausedSeconds, right.pausedSeconds),
  pauses: mergePauses(left.pauses, right.pauses),
  input: addCount(left.input, right.input),
  cacheWrite: addCount(left.cacheWrite, right.cacheWrite),
  cacheRead: addCount(left.cacheRead, right.cacheRead),
  output: addCount(left.output, right.output),
  reasoning: addCount(left.reasoning, right.reasoning),
});

/** The line's own figures. A pause with no reason still counts in the paused total. */
export const usageOf = (session: SessionSpend): UsageTotals => ({
  workingSeconds: session.workingSeconds,
  pausedSeconds: session.pausedSeconds,
  pauses:
    session.pausedSeconds !== null && session.pauseReason !== null
      ? [{ reason: session.pauseReason, seconds: session.pausedSeconds }]
      : [],
  input: session.input,
  cacheWrite: session.cacheWrite,
  cacheRead: session.cacheRead,
  output: session.output,
  reasoning: session.reasoning,
});

export const emptyUsage = (): UsageTotals => ({ ...EMPTY_USAGE, pauses: [] });
