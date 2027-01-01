import { seatText } from "@contracts/agents";
import { ALERT_KINDS, ALERT_SHOWS, type AlertKind, type AlertLimits } from "@contracts/alerts";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { CONTEXT_THRESHOLDS, DEFAULT_COMMENT_KINDS, PLAN_WARNINGS, type DefaultCommentKind, type PlanWarning } from "@contracts/settings";
import { QUERY_KEYS } from "@core/constants";
import { seatArgument, useSeatAsked } from "@shared/agents/use-seat-asked";
import { optionalWholeNumberArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useChangeAlerts, useUpdateSettings } from "@shared/settings/use-settings";
import { useQueryClient } from "@tanstack/react-query";
import { bytesOf, isLimit } from "./attachment-limit";
import { useModelActions } from "./use-model-actions";
import { useSaveScheduleAgent, useScheduleSeatCheck } from "./use-schedule-agent";

/** The settings an agent changes for the person, on every page: one action for each, with the checks its section makes. */
export const SettingsActions = () => {
  const queryClient = useQueryClient();
  const { mutateAsync: save } = useUpdateSettings();
  const { mutateAsync: changeAlerts } = useChangeAlerts();
  const { mutateAsync: saveScheduleAgent } = useSaveScheduleAgent();
  const asked = useSeatAsked("chat");
  const checkSeat = useScheduleSeatCheck();
  useModelActions(save);

  useAction(
    () => ({
      descriptor: {
        key: "chatLimits.set",
        kind: ACTION_KINDS.preference,
        description:
          "Set how long an idle conversation's agent keeps running before it stops, to come back with the next message, and how much of an earlier conversation an agent that joins it is given. 0 sets no limit. Name the parts to change.",
        arguments: {
          type: "object",
          properties: {
            idleStopMinutes: { type: "number", minimum: 0, description: "Whole minutes an agent may sit idle; 0 keeps it running." },
            handoffChars: { type: "number", minimum: 0, description: "How many characters of the earlier conversation, the newest kept; 0 gives all of it." },
          },
          required: [],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const idleStopMinutes = optionalWholeNumberArgument(args, "idleStopMinutes");
        const handoffChars = optionalWholeNumberArgument(args, "handoffChars");
        if (idleStopMinutes === undefined && handoffChars === undefined) throw new Error("name idleStopMinutes, handoffChars or both");
        const { settings } = await save({ chat: { ...(idleStopMinutes === undefined ? {} : { idleStopMinutes }), ...(handoffChars === undefined ? {} : { handoffChars }) } });
        return settings.chat;
      },
    }),
    [save],
  );

  useAction(
    () => ({
      descriptor: {
        key: "contextRing.set",
        kind: ACTION_KINDS.preference,
        description:
          "Set how full a conversation is, as a percent of what its model can hold, when the ring beside the message box turns amber and when it turns red. Red cannot be lower than amber. Name the parts to change.",
        arguments: {
          type: "object",
          properties: {
            amber: { type: "number", minimum: CONTEXT_THRESHOLDS.min, maximum: CONTEXT_THRESHOLDS.max, description: "The whole percent it turns amber at." },
            red: { type: "number", minimum: CONTEXT_THRESHOLDS.min, maximum: CONTEXT_THRESHOLDS.max, description: "The whole percent it turns red at." },
          },
          required: [],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const amber = optionalWholeNumberArgument(args, "amber");
        const red = optionalWholeNumberArgument(args, "red");
        if (amber === undefined && red === undefined) throw new Error("name amber, red or both");
        const { settings } = await save({ contextThresholds: { ...(amber === undefined ? {} : { amber }), ...(red === undefined ? {} : { red }) } });
        return settings.contextThresholds;
      },
    }),
    [save],
  );

  useAction(
    () => ({
      descriptor: {
        key: "attachments.set",
        kind: ACTION_KINDS.preference,
        description: "Set the largest file or record a message may carry, in megabytes. 0 sets no limit of the app's own, so only the agent's limits apply.",
        arguments: {
          type: "object",
          properties: { megabytes: { type: "number", minimum: 0, description: "The limit, in megabytes, such as 20 or 0.5; 0 for none." } },
          required: ["megabytes"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const limit = args.megabytes === 0 ? null : Number(args.megabytes);
        if (!isLimit(limit)) throw new Error("megabytes must be 0 for no limit, or enough to let at least one byte through");
        const { settings } = await save({ attachments: { maxBytes: limit === null ? null : bytesOf(limit) } });
        return settings.attachments;
      },
    }),
    [save],
  );

  useAction(
    () => ({
      descriptor: {
        key: "plainView.set",
        kind: ACTION_KINDS.preference,
        description: "Show agents by their own name and model alone, or with their characters: names, pictures and roles.",
        arguments: {
          type: "object",
          properties: { on: { type: "boolean", description: "Whether agents show by name and model alone." } },
          required: ["on"],
          additionalProperties: false,
        },
      },
      run: async (args) => (await save({ characters: { plain: args.on === true } })).settings.characters,
    }),
    [save],
  );

  useAction(
    () => ({
      descriptor: {
        key: "toolCalls.set",
        kind: ACTION_KINDS.preference,
        description: "Show or hide, in every conversation, the tools an agent called while it answered.",
        arguments: {
          type: "object",
          properties: { on: { type: "boolean", description: "Whether conversations show them." } },
          required: ["on"],
          additionalProperties: false,
        },
      },
      run: async (args) => ({ on: (await save({ showToolCalls: args.on === true })).settings.showToolCalls }),
    }),
    [save],
  );

  useAction(
    () => ({
      descriptor: {
        key: "commentKind.set",
        kind: ACTION_KINDS.preference,
        description: "Set what a new comment on a shift's receipt starts as. The person can pick another for each comment.",
        arguments: {
          type: "object",
          properties: { commentKind: { type: "string", enum: Object.values(DEFAULT_COMMENT_KINDS), description: "A note, a question, or a request for a change." } },
          required: ["commentKind"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const { settings } = await save({ commentKind: args.commentKind as DefaultCommentKind });
        return { commentKind: settings.commentKind };
      },
    }),
    [save],
  );

  useAction(
    () => ({
      descriptor: {
        key: "planWarnings.set",
        kind: ACTION_KINDS.preference,
        description:
          "Turn a warning about a plan on or off for the person, in every project that leaves it to them: that a plan has no gates, or that an item has no evidence. It shows on the plan's page and when its shift starts, and never keeps the shift from starting. A project's own planWarnings setting wins over this one.",
        arguments: {
          type: "object",
          properties: {
            warning: { type: "string", enum: [...PLAN_WARNINGS], description: "noGates for a plan with no gates, noEvidence for an item with no evidence." },
            on: { type: "boolean", description: "Whether the person wants it." },
          },
          required: ["warning", "on"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const { settings } = await save({ planWarnings: { [args.warning as PlanWarning]: args.on === true } });
        // What each plan is said depends on it.
        await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.everyPlan });
        return { planWarnings: settings.planWarnings };
      },
    }),
    [save, queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: "alerts.set",
        kind: ACTION_KINDS.preference,
        description:
          "Set when the control room tells the person of something about their computer: for one kind whether it shows, its notice and warning in bytes, and for what waits its days without use or hours idle. With agent, the two limits are that agent's own; own false takes them away again. For lowDisk the warning is the lower figure. Name the parts to change.",
        arguments: {
          type: "object",
          properties: {
            kind: { type: "string", enum: Object.values(ALERT_KINDS), description: "What is told." },
            shows: { type: "string", enum: Object.values(ALERT_SHOWS), description: "Nothing, notices only, or both." },
            notice: { type: "number", description: "The notice, in bytes." },
            warning: { type: "number", description: "The warning, in bytes." },
            after: { type: "number", description: "The days for unusedConversations, the hours for idleAgent." },
            agent: { type: "string", description: "The agent the limits are for, such as claude; for largeConversation, unusedConversations and idleAgent." },
            own: { type: "boolean", description: "False: the agent has no limits of its own any more." },
          },
          required: ["kind"],
          additionalProperties: false,
        },
      },
      run: async ({ kind, agent, own, ...rule }) => {
        const { notice, warning } = rule as unknown as AlertLimits;
        const part = typeof agent === "string" ? { agents: { [agent]: own === false ? null : { notice, warning } } } : rule;
        const { settings } = await changeAlerts({ kinds: { [kind as AlertKind]: part } });
        return { alerts: settings.alerts?.kinds[kind as AlertKind] };
      },
    }),
    [changeAlerts],
  );

  useAction(
    () => ({
      descriptor: {
        key: "scheduleAgent.set",
        // Schedules run by themselves, so what they run on is the person's to approve.
        kind: ACTION_KINDS.write,
        description: "Set what a schedule that names no agent runs on. The answer says when the agent does not list the model, which may still run.",
        arguments: {
          type: "object",
          properties: { seat: { type: "string", description: "`host` or `host/connection`, then `model <id>` and `effort <level>` for what is not left to the agent." } },
          required: ["seat"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const named = seatArgument(args, "seat");
        checkSeat(named);
        const { seat, note } = asked(named);
        const { scheduleDefault } = await saveScheduleAgent(seatText(seat));
        return { runsOn: scheduleDefault, ...(note === null ? {} : { note }) };
      },
    }),
    [saveScheduleAgent, asked, checkSeat],
  );

  useAction(
    () => ({
      descriptor: {
        key: "scheduleAgent.reset",
        kind: ACTION_KINDS.write,
        description: "Let a schedule that names no agent run on the first installed agent that can do what the schedule asks.",
        arguments: NO_ARGUMENTS,
      },
      run: async () => {
        await saveScheduleAgent(null);
        return { runsOn: "the first installed agent that can do what the schedule asks" };
      },
    }),
    [saveScheduleAgent],
  );

  return null;
};
