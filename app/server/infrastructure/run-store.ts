import { constants, type Dirent } from "node:fs";
import { lstat, open, readdir, type FileHandle } from "node:fs/promises";
import { isAbsolute, join, relative, sep } from "node:path";
import { RUN_PLACES, RUN_ROLES } from "../../contracts/runs.js";
import type { RunReader } from "../application/runs/run-reader.js";
import { helperNameParts, helperRunId, isLiveRunName, parseRunId, shiftRunId, type HelperName } from "../domain/runs/ids.js";
import { assembleRun, finishRuns, type RawEvidenceFile, type RawReceipt, type RawRun, type RunMarkers } from "../domain/runs/records.js";
import { NIGHTSHIFT_FOLDER } from "./config.js";

const EVIDENCE_FILE_CAP = 200;
const DATE_BUCKET = /^\d{4}-\d{2}-\d{2}$/;
const HELPER_DIR = /^(helper|review)-([a-z0-9]+)$/;

const codeOf = (error: unknown): string | undefined =>
  error instanceof Error && "code" in error && typeof error.code === "string" ? error.code : undefined;

const isAbsent = (error: unknown): boolean => {
  const code = codeOf(error);
  return code === "ENOENT" || code === "ENOTDIR" || code === "ELOOP";
};

const readText = async (path: string): Promise<string | null> => {
  let handle: FileHandle | undefined;
  try {
    const stat = await lstat(path);
    if (!stat.isFile()) return null;
    handle = await open(path, constants.O_RDONLY | (constants.O_NOFOLLOW ?? 0));
    return await handle.readFile({ encoding: "utf8" });
  } catch (error) {
    if (isAbsent(error)) return null;
    throw error;
  } finally {
    await handle?.close();
  }
};

const isDirectory = async (path: string): Promise<boolean> => {
  try {
    return (await lstat(path)).isDirectory();
  } catch (error) {
    if (isAbsent(error)) return false;
    throw error;
  }
};

const entries = async (dir: string): Promise<Dirent[]> => {
  try {
    return await readdir(dir, { withFileTypes: true });
  } catch (error) {
    if (isAbsent(error)) return [];
    throw error;
  }
};

const subdirs = async (dir: string): Promise<string[]> =>
  (await entries(dir))
    .filter((entry) => entry.isDirectory() && !entry.isSymbolicLink())
    .map((entry) => entry.name)
    .sort();

const projectRelative = (projectPath: string, path: string): string => relative(projectPath, path).split(sep).join("/");

const runRelativeOf = (runDir: string, path: string): string => relative(runDir, path).split(sep).join("/");

const markersOf = async (runDir: string): Promise<RunMarkers> => ({
  stop: (await readText(join(runDir, "STOP"))) !== null,
  ended: (await readText(join(runDir, "run", ".ended"))) !== null,
  armed: (await readText(join(runDir, "run", ".shift-armed"))) !== null,
});

const walkFiles = async (dir: string, found: string[]): Promise<void> => {
  if (found.length >= EVIDENCE_FILE_CAP) return;
  for (const entry of await entries(dir)) {
    if (found.length >= EVIDENCE_FILE_CAP) return;
    const path = join(dir, entry.name);
    if (entry.isDirectory() && !entry.isSymbolicLink()) await walkFiles(path, found);
    else if (entry.isFile()) found.push(path);
  }
};

const loadRun = async (
  projectPath: string,
  runDir: string,
  identity: Pick<RawRun, "id" | "place" | "filedOn" | "role" | "parentId" | "itemId">,
): Promise<RawRun> => {
  const receiptsDir = join(runDir, "receipts");
  const receipts: RawReceipt[] = [];
  const evidenceFiles: RawEvidenceFile[] = [];
  for (const name of (await entries(receiptsDir)).filter((entry) => entry.isFile()).map((entry) => entry.name).sort()) {
    if (!name.endsWith(".md") || name === "README.md") continue;
    const id = name.slice(0, -".md".length);
    const file = join(receiptsDir, name);
    const markdown = await readText(file);
    if (markdown === null) continue;
    receipts.push({ id, path: projectRelative(projectPath, file), markdown });
    const attached = join(receiptsDir, id);
    if (await isDirectory(attached)) {
      const files: string[] = [];
      await walkFiles(attached, files);
      for (const attachedFile of files.sort()) {
        evidenceFiles.push({ runRelative: runRelativeOf(runDir, attachedFile), path: projectRelative(projectPath, attachedFile) });
      }
    }
  }

  const findingsFile = join(runDir, "run", "evidence", "findings.jsonl");
  const evidenceDir = join(runDir, "run", "evidence");
  if (await isDirectory(evidenceDir)) {
    const files: string[] = [];
    await walkFiles(evidenceDir, files);
    for (const file of files.sort()) {
      if (file === findingsFile) continue;
      evidenceFiles.push({ runRelative: runRelativeOf(runDir, file), path: projectRelative(projectPath, file) });
    }
  }

  const snagFile = join(runDir, "inbox", "snag-log.md");
  const shiftLogFile = join(runDir, "run", "shift-log.md");
  const snagText = await readText(snagFile);
  const messagesFile = join(runDir, "inbox", "messages.md");
  const messagesText = await readText(messagesFile);
  const shiftLogText = await readText(shiftLogFile);
  const findings = await readText(findingsFile);
  return {
    ...identity,
    punchList: await readText(join(runDir, "punch-list.md")),
    segments: await readText(join(runDir, "run", "usage", "segments.tsv")),
    workerResult: await readText(join(runDir, "run", "worker-result")),
    receipts,
    findings,
    findingsPath: findings === null ? null : projectRelative(projectPath, findingsFile),
    evidenceFiles,
    snagText,
    snagPath: snagText === null ? null : projectRelative(projectPath, snagFile),
    messagesText,
    messagesPath: messagesText === null ? null : projectRelative(projectPath, messagesFile),
    shiftLogText,
    shiftLogPath: shiftLogText === null ? null : projectRelative(projectPath, shiftLogFile),
    markers: await markersOf(runDir),
  };
};

const helperRole = (name: string): HelperName["role"] | undefined => (name === "helper" || name === "review" ? name : undefined);

const collect = async (projectPath: string): Promise<RawRun[]> => {
  const root = join(projectPath, NIGHTSHIFT_FOLDER);
  if (!(await isDirectory(root))) return [];
  const raw: RawRun[] = [];

  const addShift = async (dir: string, filedOn: string | null, name: string): Promise<void> => {
    if (!isLiveRunName(name)) return;
    const place = filedOn === null ? RUN_PLACES.live : RUN_PLACES.filed;
    raw.push(
      await loadRun(projectPath, dir, {
        id: shiftRunId(filedOn, name),
        place,
        filedOn,
        role: RUN_ROLES.shift,
        parentId: null,
        itemId: null,
      }),
    );
    for (const helperName of await subdirs(join(dir, "helpers"))) {
      const match = HELPER_DIR.exec(helperName);
      const role = helperRole(match?.[1] ?? "");
      const itemId = match?.[2];
      if (role === undefined || itemId === undefined) continue;
      raw.push(
        await loadRun(projectPath, join(dir, "helpers", helperName), {
          id: helperRunId(filedOn, name, role, itemId),
          place,
          filedOn,
          role,
          parentId: shiftRunId(filedOn, name),
          itemId,
        }),
      );
    }
  };

  for (const name of await subdirs(join(root, "runs"))) await addShift(join(root, "runs", name), null, name);
  for (const bucket of await subdirs(join(root, "archive"))) {
    if (!DATE_BUCKET.test(bucket)) continue;
    const runsDir = join(root, "archive", bucket, "runs");
    for (const name of await subdirs(runsDir)) await addShift(join(runsDir, name), bucket, name);
  }
  return raw;
};

const locate = async (projectPath: string, runId: string): Promise<string | undefined> => {
  const parsed = parseRunId(runId);
  if (parsed === undefined) return undefined;
  const root = join(projectPath, NIGHTSHIFT_FOLDER);
  const runsRoot =
    parsed.place === "filed" ? join(root, "archive", parsed.filedOn, "runs") : join(root, "runs");
  const helper = helperNameParts(parsed.name);
  if (helper !== undefined) {
    const helperDir = join(runsRoot, helper.parent, "helpers", `${helper.role}-${helper.itemId}`);
    if (await isDirectory(helperDir)) return helperDir;
  }
  const shiftDir = join(runsRoot, parsed.name);
  return (await isDirectory(shiftDir)) ? shiftDir : undefined;
};

const inside = (root: string, runRelative: string): string | undefined => {
  if (runRelative === "" || runRelative.includes("\0")) return undefined;
  const abs = join(root, runRelative);
  const back = relative(root, abs);
  if (back.startsWith("..") || isAbsolute(back)) return undefined;
  return abs;
};

export const fileSystemRunReader: RunReader = {
  async readAll(projectPath) {
    return finishRuns((await collect(projectPath)).map(assembleRun));
  },

  async readRelative(projectPath, runId, runRelative) {
    const runDir = await locate(projectPath, runId);
    if (runDir === undefined) return undefined;
    const path = inside(runDir, runRelative);
    if (path === undefined) return undefined;
    return (await readText(path)) ?? undefined;
  },
};
