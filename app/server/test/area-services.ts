import { EMPTY_USAGE } from "../../contracts/history.js";
import { AgentsService } from "../application/agents/agents-service.js";
import { CatalogBridge } from "../application/chat/catalog-bridge.js";
import { ChatService } from "../application/chat/chat-service.js";
import { EventHub } from "../application/event-hub.js";
import type { HistoryQuery } from "../application/history/history-service.js";
import type { RunsApi } from "../application/runs/runs-service.js";
import { PlansService } from "../application/plans/plans-service.js";

const emptySeat = { host: "", model: "", effort: "" };
import { Scheduler } from "../application/schedules/scheduler.js";
import { ScheduleCommands } from "../application/schedules/schedule-commands.js";
import { SettingsService, type SettingsStore } from "../application/settings/settings-service.js";
import type { AreaServices } from "../entrypoints/http/area.js";
import { ProjectCommands } from "../application/projects/project-commands.js";

export const silentLogger = { info: () => undefined, warn: () => undefined, error: () => undefined };

const emptySettingsStore: SettingsStore = {
  readSettings: async () => undefined,
  writeSettings: async () => undefined,
  readBackground: async () => undefined,
  writeBackground: async () => undefined,
  removeBackground: async () => undefined,
};

const emptyHistory: HistoryQuery = {
  overview: async () => ({ total: EMPTY_USAGE, byProject: [], byRun: [], byModel: [], byTeammate: [] }),
  project: async () => undefined,
};

const notUsed = async (): Promise<never> => {
  throw new Error("this test does not use runs");
};

const emptyRuns: RunsApi = {
  list: async () => ({ projectId: "unused", runs: [] }),
  get: notUsed,
  receipt: notUsed,
  diff: notUsed,
  evidence: notUsed,
  start: notUsed,
  stop: notUsed,
  message: notUsed,
  timeline: notUsed,
};

const emptyScheduler = (): Scheduler =>
  new Scheduler(
    { list: async () => ({ schedules: [], problems: [] }), lastRun: async () => null, addRun: async () => "run", finishRun: async () => undefined, openRuns: async () => [] },
    { startPrompt: notUsed, startPlan: notUsed },
    { now: () => new Date(), setTimer: () => () => undefined, zone: "UTC" },
    silentLogger,
  );

/** Every service a route test needs, each empty; a test replaces the ones it exercises. */
export const stubAreaServices = (overrides: Partial<AreaServices> = {}): AreaServices => {
  const events = overrides.events ?? new EventHub();
  const scheduler = overrides.scheduler ?? emptyScheduler();
  const empty = { listPath: "/tmp/projects.md", projects: [] };
  const projects = overrides.projects ?? { list: () => empty, refreshed: async () => empty };
  return {
    scheduler,
    schedules: new ScheduleCommands({ ns: notUsed, runs: async () => [] }, scheduler, projects),
    projects,
    plugin: { locate: async () => ({ installed: false }) },
    events,
    settings: new SettingsService(emptySettingsStore, silentLogger),
    chat: new ChatService({
      connectors: [],
      store: { list: async () => [], save: async () => undefined, appendTranscript: async () => undefined, readTranscript: async () => undefined },
      events,
      logger: silentLogger,
      now: () => new Date(),
      folderFor: () => undefined,
      mcpUrlFor: () => "",
      environmentFor: () => ({}),
      idleStopMs: 60_000,
      setTimer: () => () => undefined,
    }),
    bridge: new CatalogBridge(events),
    projectCommands: new ProjectCommands({
      home: "/home/test",
      folders: { list: notUsed },
      list: { run: notUsed },
      probe: { stateOf: notUsed },
      projects,
    }),
    history: emptyHistory,
    runs: emptyRuns,
    plans: new PlansService({
      projects,
      plugin: { locate: async () => ({ installed: false }) },
      logger: silentLogger,
      records: {
        plans: async () => [],
        decisions: async () => [],
        workers: async () => ({ coordinator: emptySeat, helper: emptySeat, reviewer: emptySeat }),
        template: async () => null,
        assignment: async () => undefined,
      },
      run: async () => ({ ok: false, stderr: "" }),
    }),
    agents: new AgentsService({
      readHost: async () => null,
      pluginOf: async () => ({ installed: false, version: null }),
      canInstallPlugin: () => false,
      installPlugin: async () => undefined,
      keychainAvailable: () => false,
      readKey: () => null,
      saveKey: () => undefined,
      removeKey: () => undefined,
    }),
    ...overrides,
  };
};
