import { describe, expect, it } from "vitest";
import type { ScheduleRunOutcome } from "../../../contracts/schedules.js";
import { parseSchedule, type Schedule } from "../../domain/schedules/schedule.js";
import type { Clock, PromptRun, ScheduleLauncher, ScheduleStore } from "./scheduler.js";
import { Scheduler } from "./scheduler.js";

const silent = { info: () => undefined, warn: () => undefined, error: () => undefined };

const schedule = (fields: Record<string, string>, id = "aq0c"): Schedule =>
  parseSchedule(
    `---\n${Object.entries({ id, scope: "project", name: `Schedule ${id}`, status: "active", kind: "prompt", overlap: "skip", missed: "run", created: "2026-12-01 00:00 (UTC+00:00)", ...fields })
      .map(([key, value]) => `${key}: ${value}`)
      .join("\n")}\n---\n# s\n\n## Prompt\n\nCheck the open pull requests\n`,
    `${id}.md`,
    "/work/api",
  );

/** A clock the test moves by hand; timers fire when it passes them. */
const manualClock = (start: string) => {
  let now = new Date(start).getTime();
  const timers: { at: number; callback: () => void; live: boolean }[] = [];
  const clock: Clock = {
    now: () => new Date(now),
    setTimer: (callback, ms) => {
      const timer = { at: now + ms, callback, live: true };
      timers.push(timer);
      return () => {
        timer.live = false;
      };
    },
    zone: "UTC",
  };
  const advance = async (to: string) => {
    const target = new Date(to).getTime();
    for (;;) {
      const next = timers.filter((timer) => timer.live && timer.at <= target).sort((a, b) => a.at - b.at)[0];
      if (next === undefined) break;
      now = next.at;
      next.live = false;
      next.callback();
      await new Promise((resolve) => setTimeout(resolve, 0));
    }
    now = target;
  };
  return { clock, advance, live: () => timers.filter((timer) => timer.live).map((timer) => new Date(timer.at).toISOString()) };
};

const fakeStore = (schedules: Schedule[], lastRun: Date | null = null) => {
  const runs: { id: string; schedule: string; started: string; outcome?: string; session?: string; shift?: string }[] = [];
  const finished = new Map<string, string>();
  let listing = schedules;
  const store: ScheduleStore = {
    list: () => Promise.resolve({ schedules: listing, problems: [] }),
    lastRun: () => Promise.resolve(lastRun),
    addRun: (s, run) => {
      const id = `r${String(runs.length + 1)}`;
      runs.push({
        id,
        schedule: s.id,
        started: run.started.toISOString(),
        ...(run.outcome === undefined ? {} : { outcome: run.outcome }),
        ...(run.session === undefined ? {} : { session: run.session }),
        ...(run.shift === undefined ? {} : { shift: run.shift }),
      });
      return Promise.resolve(id);
    },
    finishRun: (_s, runId, run) => {
      finished.set(runId, run.outcome);
      return Promise.resolve();
    },
    openRuns: (s) => Promise.resolve(runs.filter((run) => run.schedule === s.id && run.outcome === undefined && !finished.has(run.id)).map((run) => run.id)),
  };
  return { store, runs, finished, replace: (next: Schedule[]) => (listing = next) };
};

/** A launcher whose prompt runs end only when the test says so. */
const fakeLauncher = () => {
  const prompts: { schedule: string; end: (outcome: ScheduleRunOutcome) => void; stopped: boolean }[] = [];
  const plans: string[] = [];
  const launcher: ScheduleLauncher = {
    startPrompt: (s): Promise<PromptRun> => {
      let end: (outcome: ScheduleRunOutcome) => void = () => undefined;
      const finished = new Promise<ScheduleRunOutcome>((resolve) => {
        end = resolve;
      });
      const entry = { schedule: s.id, end, stopped: false };
      prompts.push(entry);
      return Promise.resolve({
        sessionId: `session-${String(prompts.length)}`,
        finished,
        stop: () => {
          entry.stopped = true;
          end("stopped");
          return Promise.resolve();
        },
      });
    },
    startPlan: (s) => {
      plans.push(s.id);
      return Promise.resolve({ shift: `shift-${String(plans.length)}` });
    },
  };
  return { launcher, prompts, plans };
};

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("the scheduler", () => {
  it("starts a prompt run when its time comes and records how it ended", async () => {
    const time = manualClock("2026-12-06T03:00:00Z");
    const store = fakeStore([schedule({ cadence: "daily", time: "04:05" })], new Date("2026-12-05T04:05:00Z"));
    const launch = fakeLauncher();
    const scheduler = new Scheduler(store.store, launch.launcher, time.clock, silent);
    await scheduler.start();
    expect(time.live()).toEqual(["2026-12-06T04:05:00.000Z"]);
    await time.advance("2026-12-06T04:06:00Z");
    expect(store.runs).toEqual([{ id: "r1", schedule: "aq0c", started: "2026-12-06T04:05:00.000Z", session: "session-1" }]);
    launch.prompts[0]?.end("done");
    await settle();
    expect(store.finished.get("r1")).toBe("done");
  });

  it("records a run the app left open when it last stopped as stopped", async () => {
    const time = manualClock("2026-12-06T03:00:00Z");
    const store = fakeStore([schedule({ cadence: "daily", time: "04:05" })], new Date("2026-12-06T02:00:00Z"));
    await store.store.addRun(schedule({ cadence: "daily", time: "04:05" }), { started: new Date("2026-12-06T02:00:00Z"), session: "gone" });
    const scheduler = new Scheduler(store.store, fakeLauncher().launcher, time.clock, silent);
    await scheduler.start();
    expect(store.finished.get("r1")).toBe("stopped");
  });

  it("arms nothing for a paused schedule and arms it again once it is resumed", async () => {
    const time = manualClock("2026-12-06T03:00:00Z");
    const store = fakeStore([schedule({ cadence: "weekly", weekdays: "mon,fri", time: "03:00", status: "paused" })], new Date("2026-12-05T03:00:00Z"));
    const scheduler = new Scheduler(store.store, fakeLauncher().launcher, time.clock, silent);
    await scheduler.start();
    expect(time.live()).toEqual([]);
    expect(scheduler.summaries()[0]?.nextDue).toBeNull();
    store.replace([schedule({ cadence: "weekly", weekdays: "mon,fri", time: "03:00" })]);
    await scheduler.reload();
    expect(time.live()).toEqual(["2026-12-07T03:00:00.000Z"]);
  });

  it("skips a time while the last run is still going, or queues one, as the record says", async () => {
    for (const overlap of ["skip", "queue"] as const) {
      const time = manualClock("2026-12-06T00:00:00Z");
      const store = fakeStore([schedule({ cadence: "minutes", every: "15", overlap })], new Date("2026-12-06T00:00:00Z"));
      const launch = fakeLauncher();
      await new Scheduler(store.store, launch.launcher, time.clock, silent).start();
      await time.advance("2026-12-06T00:31:00Z");
      if (overlap === "skip") {
        expect(store.runs.map((run) => run.outcome ?? "started")).toEqual(["started", "skipped"]);
      } else {
        expect(store.runs.map((run) => run.outcome ?? "started")).toEqual(["started"]);
        launch.prompts[0]?.end("done");
        await settle();
        await settle();
        expect(launch.prompts).toHaveLength(2);
      }
    }
  });

  it("runs once for the times a closed app missed, or records each as missed", async () => {
    const run = fakeStore([schedule({ cadence: "daily", time: "04:00", missed: "run" })], new Date("2026-12-02T04:00:00Z"));
    const launchRun = fakeLauncher();
    await new Scheduler(run.store, launchRun.launcher, manualClock("2026-12-05T10:00:00Z").clock, silent).start();
    expect(launchRun.prompts).toHaveLength(1);

    const skip = fakeStore([schedule({ cadence: "daily", time: "04:00", missed: "skip" })], new Date("2026-12-02T04:00:00Z"));
    const launchSkip = fakeLauncher();
    await new Scheduler(skip.store, launchSkip.launcher, manualClock("2026-12-05T10:00:00Z").clock, silent).start();
    expect(launchSkip.prompts).toHaveLength(0);
    expect(skip.runs.map((entry) => [entry.started, entry.outcome])).toEqual([
      ["2026-12-03T04:00:00.000Z", "missed"],
      ["2026-12-04T04:00:00.000Z", "missed"],
      ["2026-12-05T04:00:00.000Z", "missed"],
    ]);
  });

  it("moves the timer when the record changes, and drops it when the record goes", async () => {
    const time = manualClock("2026-12-06T03:00:00Z");
    const store = fakeStore([schedule({ cadence: "daily", time: "04:05" })], new Date("2026-12-05T04:05:00Z"));
    const scheduler = new Scheduler(store.store, fakeLauncher().launcher, time.clock, silent);
    await scheduler.start();
    store.replace([schedule({ cadence: "daily", time: "05:15" })]);
    await scheduler.reload();
    expect(time.live()).toEqual(["2026-12-06T05:15:00.000Z"]);
    store.replace([]);
    await scheduler.reload();
    expect(time.live()).toEqual([]);
  });

  it("stops a prompt run at its time limit", async () => {
    const time = manualClock("2026-12-06T03:59:00Z");
    const store = fakeStore([schedule({ cadence: "daily", time: "04:00", limit: "30" })], new Date("2026-12-05T04:00:00Z"));
    const launch = fakeLauncher();
    await new Scheduler(store.store, launch.launcher, time.clock, silent).start();
    await time.advance("2026-12-06T04:31:00Z");
    await settle();
    expect(launch.prompts[0]?.stopped).toBe(true);
    expect(store.finished.get("r1")).toBe("stopped");
  });

  it("stops prompt runs when the app closes, and leaves a plan's shift going", async () => {
    const time = manualClock("2026-12-06T03:59:00Z");
    const store = fakeStore(
      [schedule({ cadence: "daily", time: "04:00" }, "pr01"), schedule({ cadence: "daily", time: "04:00", kind: "plan", plan: "Quality week" }, "pl01")],
      new Date("2026-12-05T04:00:00Z"),
    );
    const launch = fakeLauncher();
    const scheduler = new Scheduler(store.store, launch.launcher, time.clock, silent);
    await scheduler.start();
    await time.advance("2026-12-06T04:01:00Z");
    expect(launch.plans).toEqual(["pl01"]);
    expect(scheduler.runningPromptNames()).toEqual(["Schedule pr01"]);
    await scheduler.stop();
    expect(launch.prompts[0]?.stopped).toBe(true);
    expect(store.runs.find((run) => run.schedule === "pl01")).toMatchObject({ shift: "shift-1" });
    expect([...store.finished.entries()]).toEqual([["r1", "stopped"]]);
    expect(time.live()).toEqual([]);
  });
});
