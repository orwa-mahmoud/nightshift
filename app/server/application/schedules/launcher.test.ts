import { describe, expect, it } from "vitest";
import { RUN_OUTCOMES as SHIFT_OUTCOMES } from "../../../contracts/runs.js";
import { RUN_OUTCOMES } from "../../../contracts/schedules.js";
import type { StartRequest } from "../../domain/runs/actions.js";
import { parseSchedule, type Schedule } from "../../domain/schedules/schedule.js";
import { projectIdOf } from "../../domain/project.js";
import { chatServiceWith, fakeConnector } from "../../test/chat-fakes.js";
import { emptyRuns } from "../../test/area-services.js";
import { EventHub } from "../event-hub.js";
import { scheduledMessage, scheduleLauncher } from "./launcher.js";

const PROJECT = "/work/api";

const scheduleOf = (header: Record<string, string>, sections = "## Prompt\n\nCheck the open pull requests\n", projectPath: string | null = PROJECT): Schedule =>
  parseSchedule(
    `---\n${Object.entries({ id: "aq0c", scope: projectPath === null ? "person" : "project", name: "Check", status: "active", kind: "prompt", cadence: "daily", time: "07:30", created: "2026-12-01 00:00 (UTC+00:00)", ...header })
      .map(([key, value]) => `${key}: ${value}`)
      .join("\n")}\n---\n# Check\n\n${sections}`,
    "aq0c.md",
    projectPath,
  );

const launcherWith = (starts: StartRequest[] = []) => {
  const events = new EventHub();
  const { connector, launches } = fakeConnector();
  const chat = chatServiceWith([connector], { events, folders: { [projectIdOf(PROJECT)]: PROJECT } });
  const launcher = scheduleLauncher({
    chat,
    events,
    runs: {
      ...emptyRuns,
      start: (_projectId, request) => {
        starts.push(request);
        return Promise.resolve({ outcome: SHIFT_OUTCOMES.started, runId: "nightly-run" });
      },
    },
  });
  return { launcher, launches, chat };
};

describe("the schedule launcher", () => {
  it("asks the agent the prompt, the skill and the context together", () => {
    const schedule = scheduleOf({ skill: "nightshift:status" }, "## Prompt\n\nCheck the open pull requests\n\n## Context\n\nOnly the api repo.\n");
    expect(scheduledMessage(schedule)).toBe("Check the open pull requests\n\nFollow the nightshift:status skill.\n\nContext:\nOnly the api repo.");
  });

  it("runs a prompt as a session in the project's folder and finishes when the turn ends", async () => {
    const { launcher, launches } = launcherWith();
    const run = await launcher.startPrompt(scheduleOf({ host: "claude", model: "opus" }));
    const [launch] = launches;
    if (launch === undefined) throw new Error("no agent was launched");
    expect(launch.options.cwd).toBe(PROJECT);
    expect(launch.options.model).toBe("opus");
    expect(launch.sent).toEqual(["Check the open pull requests"]);
    launch.callbacks.onEvent({ kind: "turn-end", isError: false, text: "All clear." });
    expect(await run.finished).toBe(RUN_OUTCOMES.done);
  });

  it("records a failed turn as failed, and a stopped run as stopped", async () => {
    const { launcher, launches } = launcherWith();
    const failing = await launcher.startPrompt(scheduleOf({}, undefined, null));
    launches[0]?.callbacks.onEvent({ kind: "turn-end", isError: true, text: "The model refused." });
    expect(await failing.finished).toBe(RUN_OUTCOMES.failed);
    expect(launches[0]?.options.cwd).toBe("/home/ana");

    const stopped = await launcher.startPrompt(scheduleOf({}));
    await stopped.stop();
    expect(await stopped.finished).toBe(RUN_OUTCOMES.stopped);
  });

  it("refuses an agent the app cannot run", async () => {
    const { launcher } = launcherWith();
    await expect(launcher.startPrompt(scheduleOf({ host: "notepad" }))).rejects.toThrow("names an agent the app cannot run: notepad");
  });

  it("starts a plan as a background shift on the schedule's agent", async () => {
    const starts: StartRequest[] = [];
    const { launcher } = launcherWith(starts);
    const plan = scheduleOf({ kind: "plan", plan: "Nightly", host: "codex", effort: "high" }, "");
    expect(await launcher.startPlan(plan)).toEqual({ shift: "nightly-run" });
    expect(starts).toEqual([expect.objectContaining({ plan: "Nightly", host: "codex", background: true, effort: "high" })]);
    await expect(launcher.startPlan(scheduleOf({ kind: "plan", plan: "Nightly" }, "", null))).rejects.toThrow("names no project or plan");
  });
});
