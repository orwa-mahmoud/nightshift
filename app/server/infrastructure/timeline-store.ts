import { join, sep } from "node:path";
import type { TimelineReader } from "../application/runs/timeline-reader.js";
import type { TimelineRecords } from "../domain/runs/timeline.js";
import { helperNameParts, parseRunId, shiftRunId } from "../domain/runs/ids.js";
import { NIGHTSHIFT_FOLDER } from "./config.js";
import { isRecordFolder, readRecordText, recordEntries } from "./record-files.js";
import { compareText } from "../domain/text.js";

const MAX_BYTES = 2_000_000;
const DATE_BUCKET = /^\d{4}-\d{2}-\d{2}$/;
const LIVE_SHIFT = /^\.nightshift\/runs\/([a-z0-9][a-z0-9-]*)(?:\/|$)/;
const FILED_SHIFT = /^\.nightshift\/archive\/(\d{4}-\d{2}-\d{2})\/runs\/([a-z0-9][a-z0-9-]*)(?:\/|$)/;
const CARRIED_DECISION = /^\.nightshift\/inbox\/decisions\/([^/]+\.md)$/;
const HELPER_DIR = /^(helper|review)-([a-z0-9]+)$/;
const SKIPPED_RECEIPTS = new Set(["README.md", "shift-map.md", "architecture.md", "previous-report.md"]);

const fileNames = async (dir: string, include: (name: string) => boolean): Promise<string[]> =>
  (await recordEntries(dir))
    .filter((entry) => entry.isFile() && !entry.isSymbolicLink() && include(entry.name))
    .map((entry) => entry.name)
    .sort(compareText);

const isReceipt = (name: string): boolean => {
  if (!name.endsWith(".md") || name.startsWith(".") || name.startsWith("morning-") || SKIPPED_RECEIPTS.has(name)) return false;
  return !name.startsWith("x-") && !name.endsWith(".original.md");
};

const isDecision = (name: string): boolean => name.endsWith(".md") && !name.startsWith(".") && name !== "README.md";

const runField = (markdown: string): string => {
  const match = /^---\r?\n([\s\S]*?)\r?\n---/.exec(markdown);
  if (match?.[1] === undefined) return "";
  for (const line of match[1].split(/\r?\n/)) {
    if (line.startsWith("run:")) return line.slice("run:".length).trim();
  }
  return "";
};

interface ShiftLocation {
  readonly dir: string;
  readonly id: string;
  readonly name: string;
}

const locate = async (projectPath: string, runId: string): Promise<ShiftLocation | undefined> => {
  const parsed = parseRunId(runId);
  if (parsed === undefined) return undefined;
  const root = join(projectPath, NIGHTSHIFT_FOLDER);
  const filedOn = parsed.place === "filed" ? parsed.filedOn : null;
  const runsRoot = filedOn === null ? join(root, "runs") : join(root, "archive", filedOn, "runs");
  const helper = helperNameParts(parsed.name);
  const name = helper?.parent ?? parsed.name;
  const dir = join(runsRoot, name);
  if (!(await isRecordFolder(dir))) return undefined;
  return { dir, id: shiftRunId(filedOn, name), name };
};

const readNamed = async (dir: string, names: readonly string[]): Promise<{ name: string; text: string }[]> => {
  const found: { name: string; text: string }[] = [];
  for (const name of names) {
    const text = await readRecordText(join(dir, name), MAX_BYTES);
    if (text !== null) found.push({ name, text });
  }
  return found;
};

const decisionsIn = async (dir: string): Promise<{ name: string; markdown: string }[]> =>
  (await readNamed(dir, await fileNames(dir, isDecision))).map((file) => ({ name: file.name, markdown: file.text }));

/** Open decisions move to the project inbox when a run is carried forward. `run` still names the shift. */
const carriedDecisions = async (projectPath: string, shiftName: string): Promise<{ name: string; markdown: string }[]> => {
  const dir = join(projectPath, NIGHTSHIFT_FOLDER, "inbox", "decisions");
  const found: { name: string; markdown: string }[] = [];
  for (const file of await readNamed(dir, await fileNames(dir, isDecision))) {
    if (runField(file.text) === shiftName) found.push({ name: file.name, markdown: file.text });
  }
  return found;
};

const workersOf = async (shiftDir: string): Promise<{ itemId: string; text: string }[]> => {
  const found: { itemId: string; text: string }[] = [];
  for (const entry of await recordEntries(join(shiftDir, "helpers"))) {
    if (!entry.isDirectory() || entry.isSymbolicLink()) continue;
    const match = HELPER_DIR.exec(entry.name);
    const itemId = match?.[2];
    if (itemId === undefined) continue;
    const text = await readRecordText(join(shiftDir, "helpers", entry.name, "run", "worker-result"), MAX_BYTES);
    if (text !== null) found.push({ itemId, text });
  }
  return found.sort((left, right) => compareText(left.itemId, right.itemId));
};

const shiftsNamed = async (projectPath: string, name: string): Promise<string[]> => {
  const root = join(projectPath, NIGHTSHIFT_FOLDER);
  const ids: string[] = [];
  if (await isRecordFolder(join(root, "runs", name))) ids.push(name);
  for (const entry of await recordEntries(join(root, "archive"))) {
    if (!entry.isDirectory() || entry.isSymbolicLink() || !DATE_BUCKET.test(entry.name)) continue;
    if (await isRecordFolder(join(root, "archive", entry.name, "runs", name))) ids.push(shiftRunId(entry.name, name));
  }
  return ids;
};

const readShift = async (projectPath: string, shift: ShiftLocation): Promise<TimelineRecords> => {
  const receiptsDir = join(shift.dir, "receipts");
  const receiptNames = await fileNames(receiptsDir, isReceipt);
  const morningNames = await fileNames(receiptsDir, (name) => name.startsWith("morning-") && name.endsWith(".md"));
  const ledgerDir = join(shift.dir, "run", "item-sessions");
  const ledgerNames = await fileNames(ledgerDir, (name) => !name.startsWith(".") && (name.endsWith(".tsv") || name.endsWith(".md")));
  const ownDecisions = await decisionsIn(join(shift.dir, "inbox", "decisions"));
  const carried = await carriedDecisions(projectPath, shift.name);
  const seen = new Set(ownDecisions.map((decision) => decision.name));
  return {
    runId: shift.id,
    punchList: await readRecordText(join(shift.dir, "punch-list.md"), MAX_BYTES),
    shiftLog: await readRecordText(join(shift.dir, "run", "shift-log.md"), MAX_BYTES),
    ended: await readRecordText(join(shift.dir, "run", ".ended"), MAX_BYTES),
    pauses: await readRecordText(join(shift.dir, "run", "usage", "pauses.tsv"), MAX_BYTES),
    resumes: await readRecordText(join(shift.dir, "run", "usage", "resumes.tsv"), MAX_BYTES),
    marks: await readRecordText(join(shift.dir, "run", "usage", "marks.tsv"), MAX_BYTES),
    mornings: (await readNamed(receiptsDir, morningNames)).map((file) => file.text),
    decisions: [...ownDecisions, ...carried.filter((decision) => !seen.has(decision.name))],
    receipts: (await readNamed(receiptsDir, receiptNames)).map((file) => ({ name: file.name, markdown: file.text })),
    ledgers: (await readNamed(ledgerDir, ledgerNames)).map((file) => ({ name: file.name, text: file.text })),
    workers: await workersOf(shift.dir),
  };
};

export const fileSystemTimelineReader: TimelineReader = {
  async read(projectPath, runId) {
    const shift = await locate(projectPath, runId);
    return shift === undefined ? undefined : readShift(projectPath, shift);
  },

  async runsFor(projectPath, paths) {
    const ids = new Set<string>();
    for (const path of paths) {
      const normalized = path.split(sep).join("/");
      const live = LIVE_SHIFT.exec(normalized);
      if (live?.[1] !== undefined) {
        ids.add(live[1]);
        continue;
      }
      const filed = FILED_SHIFT.exec(normalized);
      if (filed?.[1] !== undefined && filed[2] !== undefined) {
        ids.add(shiftRunId(filed[1], filed[2]));
        continue;
      }
      const carried = CARRIED_DECISION.exec(normalized);
      if (carried?.[1] === undefined) continue;
      const markdown = await readRecordText(join(projectPath, NIGHTSHIFT_FOLDER, "inbox", "decisions", carried[1]), MAX_BYTES);
      const run = markdown === null ? "" : runField(markdown);
      if (run === "") continue;
      for (const id of await shiftsNamed(projectPath, run)) ids.add(id);
    }
    return [...ids].sort(compareText);
  },
};
