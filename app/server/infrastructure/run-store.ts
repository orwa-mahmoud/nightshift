import { isAbsolute, join, relative, sep } from "node:path";
import { RUN_PLACES, RUN_ROLES } from "../../contracts/runs.js";
import type { RunReader } from "../application/runs/run-reader.js";
import { helperNameParts, helperRunId, isLiveRunName, parseRunId, shiftRunId, type HelperName } from "../domain/runs/ids.js";
import { assembleRun, finishRuns, type RawEvidenceFile, type RawReceipt, type RawRun, type RunMarkers } from "../domain/runs/records.js";
import { NIGHTSHIFT_FOLDER } from "./config.js";
import { isRecordFolder, readRecordBytes, readRecordText, recordEntries } from "./record-files.js";
import { compareText } from "../domain/text.js";

const EVIDENCE_FILE_CAP = 200;
const DATE_BUCKET = /^\d{4}-\d{2}-\d{2}$/;
const HELPER_DIR = /^(helper|review)-([a-z0-9]+)$/;

const subdirs = async (dir: string): Promise<string[]> =>
  (await recordEntries(dir))
    .filter((entry) => entry.isDirectory() && !entry.isSymbolicLink())
    .map((entry) => entry.name)
    .sort(compareText);

const projectRelative = (projectPath: string, path: string): string => relative(projectPath, path).split(sep).join("/");

const runRelativeOf = (runDir: string, path: string): string => relative(runDir, path).split(sep).join("/");

const markersOf = async (runDir: string): Promise<RunMarkers> => ({
  stop: (await readRecordText(join(runDir, "STOP"))) !== null,
  ended: (await readRecordText(join(runDir, "run", ".ended"))) !== null,
  armed: (await readRecordText(join(runDir, "run", ".shift-armed"))) !== null,
});

const walkFiles = async (dir: string, found: string[]): Promise<void> => {
  if (found.length >= EVIDENCE_FILE_CAP) return;
  for (const entry of await recordEntries(dir)) {
    if (found.length >= EVIDENCE_FILE_CAP) return;
    const path = join(dir, entry.name);
    if (entry.isDirectory() && !entry.isSymbolicLink()) await walkFiles(path, found);
    else if (entry.isFile()) found.push(path);
  }
};

/** Every file under a folder, in order, up to the evidence cap; none when the folder is absent. */
const filesUnder = async (folder: string): Promise<string[]> => {
  if (!(await isRecordFolder(folder))) return [];
  const files: string[] = [];
  await walkFiles(folder, files);
  return files.toSorted(compareText);
};

const loadRun = async (
  projectPath: string,
  runDir: string,
  identity: Pick<RawRun, "id" | "place" | "filedOn" | "role" | "parentId" | "itemId">,
): Promise<Omit<RawRun, "runName" | "sessionMarkdowns">> => {
  const receiptsDir = join(runDir, "receipts");
  const receipts: RawReceipt[] = [];
  const evidenceFiles: RawEvidenceFile[] = [];
  const evidenceIn = async (folder: string, skip?: string): Promise<void> => {
    for (const file of await filesUnder(folder)) {
      if (file !== skip) evidenceFiles.push({ runRelative: runRelativeOf(runDir, file), path: projectRelative(projectPath, file) });
    }
  };
  for (const name of (await recordEntries(receiptsDir)).filter((entry) => entry.isFile()).map((entry) => entry.name).sort(compareText)) {
    if (!name.endsWith(".md") || name === "README.md") continue;
    const id = name.slice(0, -".md".length);
    const file = join(receiptsDir, name);
    const markdown = await readRecordText(file);
    if (markdown === null) continue;
    receipts.push({ id, path: projectRelative(projectPath, file), markdown });
    await evidenceIn(join(receiptsDir, id));
  }

  const findingsFile = join(runDir, "run", "evidence", "findings.jsonl");
  await evidenceIn(join(runDir, "run", "evidence"), findingsFile);

  const snagFile = join(runDir, "inbox", "snag-log.md");
  const shiftLogFile = join(runDir, "run", "shift-log.md");
  const snagText = await readRecordText(snagFile);
  const messagesFile = join(runDir, "inbox", "messages.md");
  const messagesText = await readRecordText(messagesFile);
  const shiftLogText = await readRecordText(shiftLogFile);
  const findings = await readRecordText(findingsFile);
  return {
    ...identity,
    punchList: await readRecordText(join(runDir, "punch-list.md")),
    segments: await readRecordText(join(runDir, "run", "usage", "segments.tsv")),
    workerResult: await readRecordText(join(runDir, "run", "worker-result")),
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
  if (!(await isRecordFolder(root))) return [];
  const raw: RawRun[] = [];

  const addShift = async (dir: string, filedOn: string | null, name: string): Promise<void> => {
    if (!isLiveRunName(name)) return;
    const place = filedOn === null ? RUN_PLACES.live : RUN_PLACES.filed;
    const shift = await loadRun(projectPath, dir, {
      id: shiftRunId(filedOn, name),
      place,
      filedOn,
      role: RUN_ROLES.shift,
      parentId: null,
      itemId: null,
    });
    // A helper writes its sessions into its shift's receipts, so both read them from there.
    const sessionMarkdowns = shift.receipts.map((receipt) => receipt.markdown);
    raw.push({ ...shift, runName: name, sessionMarkdowns });
    for (const helperName of await subdirs(join(dir, "helpers"))) {
      const match = HELPER_DIR.exec(helperName);
      const role = helperRole(match?.[1] ?? "");
      const itemId = match?.[2];
      if (role === undefined || itemId === undefined) continue;
      const helper = await loadRun(projectPath, join(dir, "helpers", helperName), {
        id: helperRunId(filedOn, name, role, itemId),
        place,
        filedOn,
        role,
        parentId: shiftRunId(filedOn, name),
        itemId,
      });
      raw.push({ ...helper, runName: `${name}-${role}-${itemId}`, sessionMarkdowns });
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
    if (await isRecordFolder(helperDir)) return helperDir;
  }
  const shiftDir = join(runsRoot, parsed.name);
  return (await isRecordFolder(shiftDir)) ? shiftDir : undefined;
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
    return (await readRecordText(path)) ?? undefined;
  },

  async readBytes(projectPath, runId, runRelative, maxBytes) {
    const runDir = await locate(projectPath, runId);
    if (runDir === undefined) return undefined;
    const path = inside(runDir, runRelative);
    if (path === undefined) return undefined;
    return (await readRecordBytes(path, maxBytes)) ?? undefined;
  },
};
