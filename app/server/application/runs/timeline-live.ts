import { EVENT_TYPES } from "../../../contracts/events.js";
import { RUN_ROLES } from "../../../contracts/runs.js";
import { PROJECT_STATES } from "../../../contracts/projects.js";
import { buildTimeline } from "../../domain/runs/timeline.js";
import type { EventHub } from "../event-hub.js";
import type { Logger } from "../ports.js";
import type { ProjectsQuery } from "../projects/projects-service.js";
import type { RunReader } from "./run-reader.js";
import type { TimelineReader } from "./timeline-reader.js";

/**
 * Publishes timeline moments that were not in the records the last time this run was read.
 * Existing shifts are remembered at start, so opening the app does not replay a finished night;
 * the snapshot route is that history. A record written after that is the next event.
 */
export class TimelineLive {
  readonly #projects: ProjectsQuery;
  readonly #runs: RunReader;
  readonly #timeline: TimelineReader;
  readonly #events: EventHub;
  readonly #logger: Logger;
  readonly #now: () => Date;
  readonly #seen = new Map<string, Set<string>>();
  #tail: Promise<void> = Promise.resolve();
  #unsubscribe: (() => void) | undefined;
  #closed = false;

  constructor(deps: {
    readonly projects: ProjectsQuery;
    readonly runs: RunReader;
    readonly timeline: TimelineReader;
    readonly events: EventHub;
    readonly logger: Logger;
    readonly now: () => Date;
  }) {
    this.#projects = deps.projects;
    this.#runs = deps.runs;
    this.#timeline = deps.timeline;
    this.#events = deps.events;
    this.#logger = deps.logger;
    this.#now = deps.now;
  }

  async start(): Promise<void> {
    await this.#rememberNewRuns();
    this.#unsubscribe = this.#events.subscribe((event) => {
      if (event.type === EVENT_TYPES.projectsChanged) this.#enqueue(() => this.#rememberNewRuns());
      if (event.type === EVENT_TYPES.recordsChanged) this.#enqueue(() => this.#onRecords(event.projectId, event.paths));
    });
  }

  async stop(): Promise<void> {
    this.#closed = true;
    this.#unsubscribe?.();
    await this.#tail;
  }

  #enqueue(work: () => Promise<void>): void {
    this.#tail = this.#tail.then(work).catch((error: unknown) => {
      this.#logger.error({ err: error }, "building a shift timeline failed");
    });
  }

  async #rememberNewRuns(): Promise<void> {
    for (const project of this.#projects.list().projects) {
      if (project.state !== PROJECT_STATES.ready) continue;
      const runs = await this.#runs.readAll(project.path);
      for (const run of runs) {
        if (run.role !== RUN_ROLES.shift) continue;
        const key = `${project.id}/${run.id}`;
        if (this.#seen.has(key)) continue;
        const records = await this.#timeline.read(project.path, run.id);
        const ids = records === undefined ? [] : buildTimeline(records).map((event) => event.id);
        this.#seen.set(key, new Set(ids));
      }
    }
  }

  async #onRecords(projectId: string, paths: readonly string[]): Promise<void> {
    const project = this.#projects.list().projects.find((candidate) => candidate.id === projectId);
    if (project === undefined || project.state !== PROJECT_STATES.ready) return;
    for (const runId of await this.#timeline.runsFor(project.path, paths)) {
      const records = await this.#timeline.read(project.path, runId);
      if (records === undefined) continue;
      const key = `${projectId}/${records.runId}`;
      const seen = this.#seen.get(key) ?? new Set<string>();
      const next = new Set<string>();
      for (const event of buildTimeline(records)) {
        next.add(event.id);
        if (seen.has(event.id) || this.#closed) continue;
        this.#events.publish({
          type: EVENT_TYPES.timeline,
          projectId,
          runId: records.runId,
          event,
          at: this.#now().toISOString(),
        });
      }
      this.#seen.set(key, next);
    }
  }
}
