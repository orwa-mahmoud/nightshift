import type { ScheduleSummary } from "@contracts/schedules";
import { CADENCES, WEEKDAYS, SCHEDULE_ACCESS } from "@contracts/schedules";
import { ACTION_KINDS, type ArgumentField, NO_ARGUMENTS } from "@contracts/catalog";
import { QUERY_KEYS } from "@core/constants";
import { useAgentsOverview } from "@shared/agents/use-agents";
import { noted, useSeatAsked } from "@shared/agents/use-seat-asked";
import { type SeatParts, seatOfParts } from "@shared/agents/use-seat-offer";
import { useAction } from "@shared/catalog/context";
import { readyProjects, useProjects } from "@shared/projects/use-projects";
import { useQueryClient } from "@tanstack/react-query";
import { actOnSchedule, addSchedule, changeSchedule, scheduleKeyOf } from "./api";
import { changesOf, PERSON, requestOf } from "./ScheduleDialogForm";
import { MONTH_DAY_MAX } from "./problems";
import { enumOf, noneNamed, titled } from "@shared/catalog/arguments";
import { CLEAN_MODES, MISSED, OVERLAPS } from "@shared/schedules/choices";

/** What an agent sets on a schedule, by field, with the values that fit; adding one and changing one take the same. */
const fieldArgumentsOf = (hosts: readonly string[]): Readonly<Record<string, ArgumentField>> => ({
  name: { type: "string", description: "What the schedule is called." },
  cadence: { type: "string", enum: [...CADENCES], description: "How often it runs." },
  every: { type: "number", minimum: 1, description: "For minutes or hours: how many between runs." },
  time: { type: "string", description: "The time of day it runs, HH:MM." },
  weekdays: { type: "string", description: `For weekly: the days, comma-separated, from ${WEEKDAYS.join(", ")}.` },
  monthday: { type: "number", minimum: 1, maximum: MONTH_DAY_MAX, description: "For monthly: the day of the month. A shorter month runs it on its last day." },
  date: { type: "string", description: "For once: the day, YYYY-MM-DD." },
  prompt: { type: "string", description: "What the agent does each time." },
  plan: { type: "string", description: "For a project schedule: the waiting plan it starts as a shift, by name." },
  clean: { type: "string", enum: ["", ...CLEAN_MODES], description: "For a project schedule: run Cleaner, recording what it finds (preview) or removing it (apply)." },
  skill: { type: "string", description: "For a prompt: a skill to follow, by its name in the person's library, or one the agent has itself." },
  context: { type: "string", description: "For a prompt: background it starts with." },
  host: { type: "string", description: `The agent that runs it. The agents are: ${hosts.join(", ")}. host/connection names another connection than the agent's default. Empty runs a prompt on the schedule default and a plan on its own Coordinator.` },
  model: { type: "string", description: "A model of the agent, by its id; it needs host. The answer says when the agent does not list it, which may still run." },
  effort: { type: "string", description: "An effort the model takes, such as low or high; it needs host." },
  access: { type: "string", enum: ["", ...Object.values(SCHEDULE_ACCESS)], description: "For a prompt: what its agent may reach with no one to answer it. project works in the project and its git history and never asks, and what reaches past them, the network included, is refused; full lifts the sandbox." },
  overlap: { type: "string", enum: ["", ...OVERLAPS], description: "For a prompt: what happens when it is still running as the next time comes." },
  missed: { type: "string", enum: ["", ...MISSED], description: "If a time passes while the app is closed." },
  limit: { type: "number", minimum: 1, description: "For a prompt: the longest one run may take, in minutes." },
  timezone: { type: "string", description: "The time zone its times are in, by its IANA name such as Europe/Berlin. Empty is the computer's own." },
});

/** What an agent does with the schedules on the page; `onOpen` opens one by its key. */
export const useScheduleActions = (list: readonly ScheduleSummary[], onOpen: (key: string) => void): void => {
  const projects = useProjects();
  const queryClient = useQueryClient();
  const hosts = useAgentsOverview().data?.hosts ?? [];
  const fieldArguments = fieldArgumentsOf(hosts);
  const keys = list.map(scheduleKeyOf);
  const readyIds = readyProjects(projects.data).map((project) => project.id);
  const refresh = () => void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.schedules });
  const find = (key: unknown) => {
    const schedule = list.find((candidate) => scheduleKeyOf(candidate) === key);
    if (schedule === undefined) throw noneNamed("schedule", String(key), list.map((each) => titled(scheduleKeyOf(each), each.name)));
    return schedule;
  };
  const shiftSeat = useSeatAsked("shift");
  const chatSeat = useSeatAsked("chat");
  /** Checks the agent, the model and the effort a call gives a schedule: what to tell it of a model that agent does not list. Those it `has` already stay as they are. */
  const seatNote = (args: Readonly<Record<string, unknown>>, has?: ScheduleSummary): string | null => {
    const kept: SeatParts = { host: has?.host ?? "", model: has?.model ?? "", effort: has?.effort ?? "" };
    const part = (name: keyof SeatParts): string => {
      const said = args[name];
      return typeof said === "string" ? said.trim() : kept[name];
    };
    const asked: SeatParts = { host: part("host"), model: part("model"), effort: part("effort") };
    const seat = seatOfParts(asked);
    if (seat === null || (asked.host === kept.host && asked.model === kept.model && asked.effort === kept.effort)) return null;
    const startsPlan = typeof args.plan === "string" ? args.plan !== "" : has?.kind === "plan";
    return (startsPlan ? shiftSeat(seat) : chatSeat(seat)).note;
  };
  const scheduleArgument = (description: string) => ({
    type: "object" as const,
    properties: { schedule: { type: "string" as const, enum: enumOf(keys), description } },
    required: ["schedule"],
    additionalProperties: false as const,
  });
  const act = (verb: "pause" | "resume" | "remove" | "run") => async (args: Readonly<Record<string, unknown>>) => {
    const result = await actOnSchedule(verb, find(args.schedule));
    refresh();
    return result;
  };

  useAction(
    () => ({
      descriptor: {
        key: "schedule.add",
        kind: ACTION_KINDS.write,
        description:
          "Add a schedule. Leave projectId empty for one that belongs to the person rather than a project. Give a prompt, or for a project schedule a plan, or clean (preview or apply) to run Cleaner with no agent, no prompt and no plan. minutes and hours take every; the others take time (HH:MM); weekly takes weekdays, monthly monthday, once date (YYYY-MM-DD).",
        arguments: {
          type: "object",
          properties: {
            projectId: { type: "string", enum: [PERSON, ...readyIds], description: "The project it belongs to, or empty for the person." },
            ...fieldArguments,
          },
          required: ["name", "cadence"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const { target, fields } = requestOf(args);
        const note = seatNote(args);
        const result = await addSchedule(target, fields);
        refresh();
        return { ...result, ...noted([note]) };
      },
    }),
    [readyIds.join("|"), hosts.join("|"), shiftSeat, chatSeat],
  );

  useAction(
    () => ({
      descriptor: {
        key: "schedule.change",
        kind: ACTION_KINDS.write,
        description: "Change a schedule: its name, its times, what it does or the agent it runs on, by the fields of schedule.add. A field left out stays, and an empty text takes its value off. Its past runs stay. It cannot move to another project.",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            schedule: { type: "string", enum: enumOf(keys), description: "The schedule." },
            // A number is taken off by an empty text, as every other field is.
            ...Object.fromEntries(Object.entries(fieldArguments).map(([field, argument]) => [field, argument.type === "number" ? { ...argument, type: ["number", "string"] } : argument])),
          },
          required: ["schedule"],
          additionalProperties: false,
        },
      },
      isAvailable: () => keys.length > 0,
      run: async (args) => {
        const schedule = find(args.schedule);
        const note = seatNote(args, schedule);
        const result = await changeSchedule(schedule, changesOf(args));
        refresh();
        return { ...result, ...noted([note]) };
      },
    }),
    [keys.join("|"), list.map((schedule) => JSON.stringify([schedule.name, schedule.kind, schedule.host, schedule.model, schedule.effort])).join("|"), hosts.join("|"), shiftSeat, chatSeat],
  );
  useAction(
    () => ({
      descriptor: { key: "schedule.open", kind: ACTION_KINDS.navigate, description: "Open a schedule: its last runs, and running it now, changing, pausing or removing it.", arguments: scheduleArgument("The schedule.") },
      isAvailable: () => keys.length > 0,
      run: (args) => { onOpen(scheduleKeyOf(find(args.schedule))); },
    }),
    [keys.join("|")],
  );
  useAction(
    () => ({
      descriptor: { key: "schedule.run", kind: ACTION_KINDS.write, description: "Run a schedule now, once, outside its times.", arguments: scheduleArgument("The schedule.") },
      isAvailable: () => keys.length > 0,
      run: act("run"),
    }),
    [keys.join("|")],
  );
  useAction(
    () => ({
      descriptor: { key: "schedule.pause", kind: ACTION_KINDS.write, description: "Pause a schedule until it is resumed.", arguments: scheduleArgument("The schedule.") },
      isAvailable: () => list.some((schedule) => schedule.active),
      run: act("pause"),
    }),
    [keys.join("|"), list.map((schedule) => schedule.active).join("|")],
  );
  useAction(
    () => ({
      descriptor: { key: "schedule.resume", kind: ACTION_KINDS.write, description: "Resume a paused schedule.", arguments: scheduleArgument("The schedule.") },
      isAvailable: () => list.some((schedule) => !schedule.active),
      run: act("resume"),
    }),
    [keys.join("|"), list.map((schedule) => schedule.active).join("|")],
  );
  useAction(
    () => ({
      descriptor: { key: "schedule.remove", kind: ACTION_KINDS.destructive, description: "Remove a schedule and the record of its runs.", arguments: scheduleArgument("The schedule.") },
      isAvailable: () => keys.length > 0,
      run: act("remove"),
    }),
    [keys.join("|")],
  );
};
