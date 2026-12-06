import type { ChatHost } from "../../../contracts/chat.js";
import { CHAT_HOSTS, SESSION_PURPOSES, SESSION_STATES } from "../../../contracts/chat.js";
import { EVENT_TYPES } from "../../../contracts/events.js";
import { RUN_OUTCOMES } from "../../../contracts/schedules.js";
import { projectIdOf } from "../../domain/project.js";
import type { Schedule } from "../../domain/schedules/schedule.js";
import type { ChatService } from "../chat/chat-service.js";
import type { EventHub } from "../event-hub.js";
import type { RunsApi } from "../runs/runs-service.js";
import type { PromptRun, ScheduleLauncher } from "./scheduler.js";

/** The agent a schedule runs on when it names none. */
export const DEFAULT_SCHEDULE_HOST: ChatHost = CHAT_HOSTS.claude;

const hostOf = (schedule: Schedule): ChatHost => {
  const host = schedule.host ?? DEFAULT_SCHEDULE_HOST;
  if (!(Object.values(CHAT_HOSTS) as string[]).includes(host)) throw new Error(`the schedule ${schedule.id} names an agent the app cannot run: ${host}`);
  return host as ChatHost;
};

/** What the agent is asked: the prompt, the skill to follow, and the context the person gave. */
export const scheduledMessage = (schedule: Schedule): string =>
  [
    schedule.prompt ?? "",
    schedule.skill === null ? "" : `Follow the ${schedule.skill} skill.`,
    schedule.context === null ? "" : `Context:\n${schedule.context}`,
  ]
    .filter((part) => part !== "")
    .join("\n\n");

/**
 * A prompt runs as a chat session on the schedule's agent, in its project's folder, so its
 * transcript and its questions show in the app like any other. A plan starts as a background shift.
 */
export const scheduleLauncher = (deps: { readonly chat: ChatService; readonly events: EventHub; readonly runs: RunsApi }): ScheduleLauncher => ({
  async startPrompt(schedule: Schedule): Promise<PromptRun> {
    const session = await deps.chat.start({
      host: hostOf(schedule),
      purpose: schedule.projectPath === null ? SESSION_PURPOSES.assistant : SESSION_PURPOSES.run,
      ...(schedule.projectPath === null ? {} : { projectId: projectIdOf(schedule.projectPath) }),
      ...(schedule.model === null ? {} : { model: schedule.model }),
    });
    let settle: (outcome: (typeof RUN_OUTCOMES)[keyof typeof RUN_OUTCOMES]) => void = () => undefined;
    const finished = new Promise<(typeof RUN_OUTCOMES)[keyof typeof RUN_OUTCOMES]>((resolve) => {
      settle = resolve;
    });
    const unsubscribe = deps.events.subscribe((event) => {
      if (event.type !== EVENT_TYPES.chat || event.sessionId !== session.id) return;
      if (event.event.kind === "turn-end") {
        unsubscribe();
        settle(event.event.isError ? RUN_OUTCOMES.failed : RUN_OUTCOMES.done);
      } else if (event.event.kind === "state" && event.event.state === SESSION_STATES.ended) {
        unsubscribe();
        settle(RUN_OUTCOMES.stopped);
      }
    });
    await deps.chat.send(session.id, scheduledMessage(schedule));
    return {
      sessionId: session.id,
      finished,
      async stop() {
        await deps.chat.stopSession(session.id);
        unsubscribe();
        settle(RUN_OUTCOMES.stopped);
      },
    };
  },

  async startPlan(schedule: Schedule): Promise<{ shift: string }> {
    if (schedule.projectPath === null || schedule.plan === null) throw new Error(`the schedule ${schedule.id} starts a plan but names no project or plan`);
    const receipt = await deps.runs.start(projectIdOf(schedule.projectPath), {
      plan: schedule.plan,
      host: hostOf(schedule),
      background: true,
      model: schedule.model,
      effort: schedule.effort,
      settings: null,
      branch: null,
    });
    return { shift: receipt.runId };
  },
});
