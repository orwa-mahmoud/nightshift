import { lstat, open, readdir, type FileHandle } from "node:fs/promises";
import { join } from "node:path";
import type { HistorySubject } from "../../contracts/history.js";
import type { HistoryRecords, ProjectRecords, RunRecords } from "../application/history/history-service.js";
import type { Logger } from "../application/ports.js";
import { sessionLinesFromLedger, sessionLinesFromReceipt } from "../domain/history/sessions.js";
import { NIGHTSHIFT_FOLDER } from "./config.js";
import { compareText } from "../domain/text.js";

/** A receipt's session block is at the top. Past this, the file is evidence, not a history record. */
const MAX_BYTES = 2_000_000;

const SKIPPED_RECEIPTS = new Set(["README.md", "shift-map.md", "architecture.md", "previous-report.md"]);

const isMissing = (error: unknown): boolean =>
  error instanceof Error && "code" in error && (error.code === "ENOENT" || error.code === "ENOTDIR");

const safeName = (name: string): boolean => name !== "." && name !== ".." && !name.includes("/") && !name.includes("\\") && !name.includes("\0");

const isItemReceipt = (name: string): boolean => {
  if (!name.endsWith(".md") || name.startsWith(".") || SKIPPED_RECEIPTS.has(name)) return false;
  return !name.startsWith("morning-") && !name.startsWith("x-") && !name.endsWith(".original.md");
};

const memberName = (text: string): string | null => {
  const line = text.split(/\r?\n/, 1)[0]?.trim() ?? "";
  if (line === "" || line.length > 200 || /[\s/\\]/.test(line)) return null;
  return line;
};

/**
 * Reads the project's own record files and does not follow a link out of them. The item-sessions
 * ledger, once the run has one, is the figure the runtime keeps: the copy in the receipt cannot
 * change it afterwards.
 */
export const historyRecords = (logger: Logger): HistoryRecords => {
  const warn = (path: string, error: unknown): void => {
    logger.warn({ err: error, path }, "reading a history record failed");
  };

  const readRegular = async (path: string): Promise<string | undefined> => {
    let handle: FileHandle | undefined;
    try {
      const info = await lstat(path);
      if (!info.isFile()) return undefined;
      handle = await open(path, "r");
      const length = Math.min(info.size, MAX_BYTES);
      const buffer = Buffer.alloc(length);
      if (length > 0) await handle.read(buffer, 0, length, 0);
      return buffer.toString("utf8");
    } catch (error) {
      if (!isMissing(error)) warn(path, error);
      return undefined;
    } finally {
      await handle?.close();
    }
  };

  const directoryNames = async (path: string): Promise<string[]> => {
    try {
      const entries = await readdir(path, { withFileTypes: true });
      return entries
        .filter((entry) => entry.isDirectory() && !entry.isSymbolicLink() && safeName(entry.name))
        .map((entry) => entry.name)
        .sort(compareText);
    } catch (error) {
      if (!isMissing(error)) warn(path, error);
      return [];
    }
  };

  const fileNames = async (path: string, include: (name: string) => boolean): Promise<string[] | undefined> => {
    try {
      const entries = await readdir(path, { withFileTypes: true });
      return entries
        .filter((entry) => entry.isFile() && !entry.isSymbolicLink() && safeName(entry.name) && include(entry.name))
        .map((entry) => entry.name)
        .sort(compareText);
    } catch (error) {
      if (!isMissing(error)) warn(path, error);
      return undefined;
    }
  };

  const linesOf = async (runDir: string): Promise<string[]> => {
    const receiptsDir = join(runDir, "receipts");
    const names = await fileNames(receiptsDir, isItemReceipt);
    if (names === undefined) return [];
    const lines: string[] = [];
    for (const name of names) {
      const ledger = await readRegular(join(runDir, "run", "item-sessions", `${name}.tsv`));
      if (ledger !== undefined) {
        lines.push(...sessionLinesFromLedger(ledger));
        continue;
      }
      const receipt = await readRegular(join(receiptsDir, name));
      if (receipt !== undefined) lines.push(...sessionLinesFromReceipt(receipt));
    }
    return lines;
  };

  const runRecord = async (runDir: string, name: string, filed: boolean): Promise<RunRecords> => {
    const member = await readRegular(join(runDir, "run", "member-settings"));
    return { name, filed, member: member === undefined ? null : memberName(member), lines: await linesOf(runDir) };
  };

  const subjectsOf = async (archive: string): Promise<HistorySubject[]> => {
    const folder = join(archive, "history");
    const names = await fileNames(folder, (name) => name.endsWith(".md"));
    if (names === undefined) return [];
    const subjects: HistorySubject[] = [];
    for (const name of names) {
      const text = await readRegular(join(folder, name));
      if (text !== undefined) subjects.push({ name: name.slice(0, -".md".length), text });
    }
    return subjects;
  };

  const indexText = async (archive: string): Promise<string | null> => {
    const current = await readRegular(join(archive, "history-index.md"));
    if (current !== undefined) return current;
    const older = await readRegular(join(archive, "index.md"));
    if (older?.startsWith("# Archived shifts")) return older;
    return null;
  };

  return {
    async read(projectPath: string): Promise<ProjectRecords> {
      const root = join(projectPath, NIGHTSHIFT_FOLDER);
      const archive = join(root, "archive");
      const runs: RunRecords[] = [];
      for (const name of await directoryNames(join(root, "runs"))) {
        runs.push(await runRecord(join(root, "runs", name), name, false));
      }
      for (const folder of await directoryNames(archive)) {
        const runsDir = join(archive, folder, "runs");
        for (const name of await directoryNames(runsDir)) {
          runs.push(await runRecord(join(runsDir, name), name, true));
        }
      }
      return { indexText: await indexText(archive), subjects: await subjectsOf(archive), runs };
    },
  };
};
