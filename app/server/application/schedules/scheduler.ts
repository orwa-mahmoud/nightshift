import type { ScheduleRunOutcome, ScheduleSummary } from "../../../contracts/schedules.js";
import { RUN_OUTCOMES } from "../../../contracts/schedules.js";
import { dueBetween, nextDue, pausedAt } from "../../domain/schedules/next-due.js";
import type { Schedule } from "../../domain/schedules/schedule.js";
import type { Logger } from "../ports.js";
import { projectIdOf } from "../../domain/project.js";

/** The longest a timer can wait in Node; a later due time is re-armed when this one fires. */
const MAX_TIMER_MS = 2_147_483_647;
/** At most this many missed times are recorded for one schedule after the app was closed. */
const MISSED_RECORD_LIMIT = 50;

export interface ScheduleListing {
  readonly schedules: readonly Schedule[];
  /** Records the app could not read, each with why; they never run. */
  readonly problems: readonly { readonly file: string; readonly reason: string }[];
}

export interface ScheduleStore {
  list(): Promise<ScheduleListing>;
  /** When the schedule last ran, from its run records; null when it never has. */
  lastRun(schedule: Schedule): Promise<Date | null>;
  addRun(schedule: Schedule, run: { readonly started: Date; readonly outcome?: ScheduleRunOutcome; readonly session?: string; readonly shift?: string }): Promise<string>;
  finishRun(schedule: Schedule, runId: string, run: { readonly ended: Date; readonly outcome: ScheduleRunOutcome }): Promise<void>;
  /** The schedule's runs that have no end recorded. */
  openRuns(schedule: Schedule): Promise<readonly string[]>;
}

export interface PromptRun {
  readonly sessionId: string;
  /** Resolves with how the run ended. */
  readonly finished: Promise<ScheduleRunOutcome>;
  stop(): Promise<void>;
}

export interface ScheduleLauncher {
  startPrompt(schedule: Schedule): Promise<PromptRun>;
  /** Starts the plan as a background shift; its own watchman finishes it, even after the app closes. */
  startPlan(schedule: Schedule): Promise<{ readonly shift: string }>;
}

export interface Clock {
  now(): Date;
  setTimer(callback: () => void, ms: number): () => void;
  readonly zone: string;
}

interface Running {
  readonly schedule: Schedule;
  readonly runId: string;
  readonly prompt: PromptRun;
  readonly stopLimit: () => void;
}

/**
 * Runs schedules while the app is open: one timer per schedule at its next due time. Nothing is
 * registered with the operating system; closing the app stops every timer and every prompt run,
 * while a plan's shift goes on under its own watchman.
 */
export class Scheduler {
  readonly #store: ScheduleStore;
  readonly #launcher: ScheduleLauncher;
  readonly #clock: Clock;
  readonly #logger: Logger;
  readonly #timers = new Map<string, () => void>();
  readonly #running = new Map<string, Running>();
  readonly #queued = new Set<string>();
  #listing: ScheduleListing = { schedules: [], problems: [] };
  readonly #fingerprints = new Map<string, string>();
  #stopped = false;

  constructor(store: ScheduleStore, launcher: ScheduleLauncher, clock: Clock, logger: Logger) {
    this.#store = store;
    this.#launcher = launcher;
    this.#clock = clock;
    this.#logger = logger;
  }

  /** Loads the schedules, settles what the closed app missed, and arms a timer for each. */
  async start(): Promise<void> {
    this.#listing = await this.#store.list();
    for (const problem of this.#listing.problems) this.#logger.warn(problem, "a schedule record cannot be read and will not run");
    for (const schedule of this.#listing.schedules) {
      await this.#closeLeftOpen(schedule);
      await this.#catchUp(schedule);
      this.#arm(schedule);
    }
  }

  /** A run the app was running when it last stopped, without recording its end, ended then: nothing runs it now. */
  async #closeLeftOpen(schedule: Schedule): Promise<void> {
    for (const runId of await this.#store.openRuns(schedule)) {
      await this.#store.finishRun(schedule, runId, { ended: this.#clock.now(), outcome: RUN_OUTCOMES.stopped });
      this.#logger.info({ schedule: schedule.id, run: runId }, "a run left open when the app last stopped is recorded as stopped");
    }
  }

  /** Reads the records again: a changed schedule gets a new timer, a removed one loses its timer. */
  async reload(): Promise<void> {
    if (this.#stopped) return;
    this.#listing = await this.#store.list();
    const ids = new Set(this.#listing.schedules.map((schedule) => this.#key(schedule)));
    for (const [key, cancel] of this.#timers) {
      if (ids.has(key)) continue;
      cancel();
      this.#timers.delete(key);
      this.#fingerprints.delete(key);
    }
    for (const schedule of this.#listing.schedules) {
      if (this.#fingerprints.get(this.#key(schedule)) !== JSON.stringify(schedule)) this.#arm(schedule);
    }
  }

  summaries(): ScheduleSummary[] {
    const now = this.#clock.now();
    return this.#listing.schedules.map((schedule) => {
      const due = pausedAt(schedule, now, this.#clock.zone) ? null : nextDue(schedule, now, this.#clock.zone);
      return {
        id: schedule.id,
        scope: schedule.scope,
        projectPath: schedule.projectPath,
        projectId: schedule.projectPath === null ? null : projectIdOf(schedule.projectPath),
        name: schedule.name,
        active: schedule.active,
        cadence: schedule.cadence,
        kind: schedule.kind,
        host: schedule.host,
        nextDue: due?.toISOString() ?? null,
        running: this.#running.has(this.#key(schedule)),
        file: schedule.file,
      };
    });
  }

  problems(): ScheduleListing["problems"] {
    return this.#listing.problems;
  }

  /** Runs a schedule now, as its own time would, overlap rule included. */
  async runNow(scope: string, id: string, projectPath: string | null): Promise<void> {
    const schedule = this.#listing.schedules.find((candidate) => candidate.id === id && candidate.scope === scope && candidate.projectPath === projectPath);
    if (schedule === undefined) throw new Error(`no schedule ${id} in ${scope === "person" ? "the person's schedules" : (projectPath ?? "")}`);
    await this.#fire(schedule);
  }

  /** The prompt runs closing the app will stop, by schedule name. */
  runningPromptNames(): string[] {
    return [...this.#running.values()].map((running) => running.schedule.name);
  }

  async stop(): Promise<void> {
    this.#stopped = true;
    for (const cancel of this.#timers.values()) cancel();
    this.#timers.clear();
    const stopping = [...this.#running.values()];
    // Each run leaves the running list first, so its own ending does not record it a second time.
    this.#running.clear();
    await Promise.all(
      stopping.map(async (running) => {
        running.stopLimit();
        await running.prompt.stop();
        await this.#store.finishRun(running.schedule, running.runId, { ended: this.#clock.now(), outcome: RUN_OUTCOMES.stopped });
      }),
    );
  }

  #key(schedule: Schedule): string {
    return `${schedule.scope}:${schedule.projectPath ?? ""}:${schedule.id}`;
  }

  async #catchUp(schedule: Schedule): Promise<void> {
    const now = this.#clock.now();
    const since = (await this.#store.lastRun(schedule)) ?? schedule.createdAt;
    const missed = dueBetween(schedule, since, now, this.#clock.zone, MISSED_RECORD_LIMIT).filter((time) => !pausedAt(schedule, time, this.#clock.zone));
    if (missed.length === 0) return;
    if (schedule.missed === "run") {
      await this.#fire(schedule);
      return;
    }
    for (const time of missed) await this.#store.addRun(schedule, { started: time, outcome: RUN_OUTCOMES.missed });
  }

  #arm(schedule: Schedule): void {
    const key = this.#key(schedule);
    this.#timers.get(key)?.();
    this.#timers.delete(key);
    this.#fingerprints.set(key, JSON.stringify(schedule));
    // A paused schedule waits for its resume, which writes the record and arms it again.
    if (this.#stopped || !schedule.active) return;
    const now = this.#clock.now();
    let due = nextDue(schedule, now, this.#clock.zone);
    while (due !== null && pausedAt(schedule, due, this.#clock.zone)) due = nextDue(schedule, due, this.#clock.zone);
    if (due === null) return;
    const wait = Math.max(0, due.getTime() - now.getTime());
    if (wait > MAX_TIMER_MS) {
      this.#timers.set(key, this.#clock.setTimer(() => { this.#arm(schedule); }, MAX_TIMER_MS));
      return;
    }
    this.#timers.set(
      key,
      this.#clock.setTimer(() => {
        this.#timers.delete(key);
        void this.#fire(schedule)
          .catch((error: unknown) => { this.#logger.error({ err: error, schedule: schedule.id, file: schedule.file }, "a scheduled run failed to start"); })
          .finally(() => { this.#arm(schedule); });
      }, wait),
    );
  }

  async #fire(schedule: Schedule): Promise<void> {
    const key = this.#key(schedule);
    if (this.#running.has(key)) {
      if (schedule.overlap === "queue") {
        this.#queued.add(key);
        return;
      }
      await this.#store.addRun(schedule, { started: this.#clock.now(), outcome: RUN_OUTCOMES.skipped });
      return;
    }
    const started = this.#clock.now();
    if (schedule.kind === "plan") {
      try {
        const { shift } = await this.#launcher.startPlan(schedule);
        await this.#store.addRun(schedule, { started, shift });
      } catch (error) {
        await this.#store.addRun(schedule, { started, outcome: RUN_OUTCOMES.failed });
        throw error;
      }
      return;
    }
    let prompt: PromptRun;
    try {
      prompt = await this.#launcher.startPrompt(schedule);
    } catch (error) {
      await this.#store.addRun(schedule, { started, outcome: RUN_OUTCOMES.failed });
      throw error;
    }
    const runId = await this.#store.addRun(schedule, { started, session: prompt.sessionId });
    const stopLimit =
      schedule.limitMinutes === null
        ? () => undefined
        : this.#clock.setTimer(() => {
            void prompt.stop();
          }, schedule.limitMinutes * 60_000);
    this.#running.set(key, { schedule, runId, prompt, stopLimit });
    void prompt.finished
      .then(async (outcome) => {
        if (!this.#running.has(key)) return;
        stopLimit();
        this.#running.delete(key);
        await this.#store.finishRun(schedule, runId, { ended: this.#clock.now(), outcome });
        if (this.#queued.delete(key)) await this.#fire(schedule);
      })
      .catch((error: unknown) => { this.#logger.error({ err: error, schedule: schedule.id }, "finishing a scheduled run failed"); });
  }
}
