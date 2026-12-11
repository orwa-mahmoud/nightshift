import { PROJECT_STATES } from "../../../contracts/projects.js";
import type { EvidenceDocument, ReceiptDocument, RunActionReceipt, RunDetail, RunDiffResponse, RunErrorCode, RunsResponse } from "../../../contracts/runs.js";
import { EVIDENCE_KINDS, RECEIPT_IMAGE_MAX_BYTES, RECEIPTS_FOLDER, RUN_OUTCOMES, receiptImageType } from "../../../contracts/runs.js";
import type { TimelineResponse } from "../../../contracts/timeline.js";
import type { MessageRequest, StartRequest, StopRequest } from "../../domain/runs/actions.js";
import { evidenceFilePath, nsRunName } from "../../domain/runs/ids.js";
import { findingRecord, toSummary } from "../../domain/runs/records.js";
import { buildTimeline } from "../../domain/runs/timeline.js";
import type { ProjectsQuery } from "../projects/projects-service.js";
import type { RunReader } from "./run-reader.js";
import type { TimelineReader } from "./timeline-reader.js";
import { runBranchOf } from "../../domain/runs/branch.js";
import type { DiffReader } from "./diff-reader.js";

export class RunNotFoundError extends Error {
  constructor() {
    super("run not found");
    this.name = "RunNotFoundError";
  }
}

export class RunActionFailed extends Error {
  constructor(readonly code: Exclude<RunErrorCode, "invalid-run-action">) {
    super(code);
    this.name = "RunActionFailed";
  }
}

export interface ShiftControlResult {
  readonly ok: true;
  readonly runId: string;
}

export interface ShiftControlRefusal {
  readonly ok: false;
  readonly code: Exclude<RunErrorCode, "invalid-run-action">;
}

/** Start, stop and message go through `ns`. The server does not write those records itself. */
export interface ShiftControl {
  start(projectPath: string, request: StartRequest): Promise<ShiftControlResult | ShiftControlRefusal>;
  stop(projectPath: string, runName: string, reason: string | null): Promise<ShiftControlResult | ShiftControlRefusal>;
  message(projectPath: string, runName: string, text: string): Promise<ShiftControlResult | ShiftControlRefusal>;
}

/** An image from a run's receipts folder, and the type it is served as. */
export interface RunImage {
  readonly bytes: Buffer;
  readonly type: string;
}

export interface RunsApi {
  list(projectId: string): Promise<RunsResponse>;
  get(projectId: string, runId: string): Promise<RunDetail>;
  receipt(projectId: string, runId: string, receiptId: string): Promise<ReceiptDocument>;
  evidence(projectId: string, runId: string, evidenceId: string): Promise<EvidenceDocument>;
  image(projectId: string, runId: string, receiptsPath: string): Promise<RunImage>;
  start(projectId: string, request: StartRequest): Promise<RunActionReceipt>;
  stop(projectId: string, runId: string, request: StopRequest): Promise<RunActionReceipt>;
  message(projectId: string, runId: string, request: MessageRequest): Promise<RunActionReceipt>;
  timeline(projectId: string, runId: string): Promise<TimelineResponse>;
  diff(projectId: string, runId: string): Promise<RunDiffResponse>;
}

interface Dependencies {
  readonly projects: ProjectsQuery;
  readonly reader: RunReader;
  readonly timeline: TimelineReader;
  readonly control: ShiftControl;
  readonly git: DiffReader;
}

const refused = (result: ShiftControlResult | ShiftControlRefusal): result is ShiftControlRefusal => !result.ok;

export class RunsService implements RunsApi {
  readonly #projects: ProjectsQuery;
  readonly #reader: RunReader;
  readonly #timeline: TimelineReader;
  readonly #control: ShiftControl;
  readonly #git: DiffReader;

  constructor(deps: Dependencies) {
    this.#git = deps.git;
    this.#projects = deps.projects;
    this.#reader = deps.reader;
    this.#timeline = deps.timeline;
    this.#control = deps.control;
  }

  async list(projectId: string): Promise<RunsResponse> {
    const projectPath = this.#ready(projectId);
    const runs = await this.#reader.readAll(projectPath);
    return { projectId, runs: runs.map(toSummary) };
  }

  async get(projectId: string, runId: string): Promise<RunDetail> {
    return this.#run(projectId, runId);
  }

  /** What the run changed on its branch since it started; a problem instead when that cannot be read. */
  async diff(projectId: string, runId: string): Promise<RunDiffResponse> {
    const projectPath = this.#ready(projectId);
    await this.#runAt(projectPath, runId);
    const where = runBranchOf(
      (await this.#reader.readRelative(projectPath, runId, "run/shift-worktree")) ?? null,
      (await this.#reader.readRelative(projectPath, runId, "run/branch")) ?? null,
    );
    if (where === null) return { diff: null, problem: "This run records no branch." };
    const cwd = where.checkout ?? projectPath;
    try {
      const base = where.base ?? (await this.#git.mergeBase(cwd, where.branch));
      const read = await this.#git.diff(cwd, base, where.branch);
      return { diff: { branch: where.branch, base, ...read }, problem: null };
    } catch (error) {
      return { diff: null, problem: error instanceof Error ? error.message : String(error) };
    }
  }

  async receipt(projectId: string, runId: string, receiptId: string): Promise<ReceiptDocument> {
    const projectPath = this.#ready(projectId);
    const run = await this.#runAt(projectPath, runId);
    const link = run.receipts.find((receipt) => receipt.id === receiptId);
    if (link === undefined) throw new RunNotFoundError();
    const markdown = await this.#reader.readRelative(projectPath, runId, `receipts/${receiptId}.md`);
    if (markdown === undefined) throw new RunNotFoundError();
    return { id: link.id, itemId: link.itemId, path: link.path, markdown };
  }

  async evidence(projectId: string, runId: string, evidenceId: string): Promise<EvidenceDocument> {
    const projectPath = this.#ready(projectId);
    const run = await this.#runAt(projectPath, runId);
    const link = run.evidence.find((item) => item.id === evidenceId);
    if (link === undefined) throw new RunNotFoundError();
    if (link.kind === EVIDENCE_KINDS.finding) {
      const text = await this.#reader.readRelative(projectPath, runId, "run/evidence/findings.jsonl");
      const record = text === undefined ? undefined : findingRecord(text, evidenceId);
      if (record === undefined) throw new RunNotFoundError();
      return { kind: EVIDENCE_KINDS.finding, id: evidenceId, path: link.path, record };
    }
    const text = await this.#reader.readRelative(projectPath, runId, evidenceFilePath(evidenceId));
    if (text === undefined) throw new RunNotFoundError();
    return { kind: EVIDENCE_KINDS.file, id: evidenceId, path: link.path, text };
  }

  async image(projectId: string, runId: string, receiptsPath: string): Promise<RunImage> {
    const type = receiptImageType(receiptsPath);
    if (type === undefined) throw new RunNotFoundError();
    const projectPath = this.#ready(projectId);
    const bytes = await this.#reader.readBytes(projectPath, runId, `${RECEIPTS_FOLDER}/${receiptsPath}`, RECEIPT_IMAGE_MAX_BYTES);
    if (bytes === undefined) throw new RunNotFoundError();
    return { bytes, type };
  }

  async start(projectId: string, request: StartRequest): Promise<RunActionReceipt> {
    const projectPath = this.#ready(projectId);
    const result = await this.#control.start(projectPath, request);
    if (refused(result)) throw new RunActionFailed(result.code);
    return { outcome: RUN_OUTCOMES.started, runId: result.runId };
  }

  async stop(projectId: string, runId: string, request: StopRequest): Promise<RunActionReceipt> {
    const projectPath = this.#ready(projectId);
    await this.#runAt(projectPath, runId);
    const result = await this.#control.stop(projectPath, nsRunName(runId), request.reason);
    if (refused(result)) throw new RunActionFailed(result.code);
    return { outcome: RUN_OUTCOMES.stopped, runId };
  }

  async timeline(projectId: string, runId: string): Promise<TimelineResponse> {
    const projectPath = this.#ready(projectId);
    const records = await this.#timeline.read(projectPath, runId);
    if (records === undefined) throw new RunNotFoundError();
    return { projectId, runId: records.runId, events: buildTimeline(records) };
  }

  async message(projectId: string, runId: string, request: MessageRequest): Promise<RunActionReceipt> {
    const projectPath = this.#ready(projectId);
    await this.#runAt(projectPath, runId);
    const result = await this.#control.message(projectPath, nsRunName(runId), request.text);
    if (refused(result)) throw new RunActionFailed(result.code);
    return { outcome: RUN_OUTCOMES.sent, runId };
  }

  #ready(projectId: string): string {
    const project = this.#projects.list().projects.find((candidate) => candidate.id === projectId);
    if (project?.state !== PROJECT_STATES.ready) throw new RunNotFoundError();
    return project.path;
  }

  async #run(projectId: string, runId: string): Promise<RunDetail> {
    return this.#runAt(this.#ready(projectId), runId);
  }

  async #runAt(projectPath: string, runId: string): Promise<RunDetail> {
    const run = (await this.#reader.readAll(projectPath)).find((candidate) => candidate.id === runId);
    if (run === undefined) throw new RunNotFoundError();
    return run;
  }
}
