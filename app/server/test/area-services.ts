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
  readSettings: () => Promise.resolve(),
  writeSettings: () => Promise.resolve(),
  readBackground: () => Promise.resolve(undefined),
  writeBackground: () => Promise.resolve(),
  removeBackground: () => Promise.resolve(),
};

const emptyHistory: HistoryQuery = {
  overview: () => Promise.resolve({ total: EMPTY_USAGE, byProject: [], byRun: [], byModel: [], byTeammate: [], models: [] }),
  project: () => Promise.resolve(undefined),
};

const notUsed = (): Promise<never> => Promise.reject(new Error("this test does not use runs"));

export const emptyRuns: RunsApi = {
  list: () => Promise.resolve({ projectId: "unused", runs: [] }),
  get: notUsed,
  receipt: notUsed,
  diff: notUsed,
  evidence: notUsed,
  image: notUsed,
  start: notUsed,
  stop: notUsed,
  message: notUsed,
  timeline: notUsed,
};

const emptyScheduler = (): Scheduler =>
  new Scheduler(
    { list: () => Promise.resolve({ schedules: [], problems: [] }), lastRun: () => Promise.resolve(null), addRun: () => Promise.resolve("run"), finishRun: () => Promise.resolve(), openRuns: () => Promise.resolve([]) },
    { startPrompt: notUsed, startPlan: notUsed },
    { now: () => new Date(), setTimer: () => () => undefined, zone: "UTC" },
    silentLogger,
  );

/** Every service a route test needs, each empty; a test replaces the ones it exercises. */
export const stubAreaServices = (overrides: Partial<AreaServices> = {}): AreaServices => {
  const events = overrides.events ?? new EventHub();
  const scheduler = overrides.scheduler ?? emptyScheduler();
  const empty = { listPath: "/tmp/projects.md", projects: [] };
  const projects = overrides.projects ?? { list: () => empty, refreshed: () => Promise.resolve(empty) };
  return {
    scheduler,
    schedules: new ScheduleCommands({ ns: notUsed, runs: () => Promise.resolve([]) }, scheduler, projects),
    projects,
    plugin: { locate: () => Promise.resolve({ installed: false }) },
    events,
    settings: new SettingsService(emptySettingsStore, silentLogger),
    chat: new ChatService({
      connectors: [],
      store: { list: () => Promise.resolve([]), save: () => Promise.resolve(), appendTranscript: () => Promise.resolve(), readTranscript: () => Promise.resolve(undefined) },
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
      plugin: { locate: () => Promise.resolve({ installed: false }) },
      logger: silentLogger,
      records: {
        plans: () => Promise.resolve([]),
        decisions: () => Promise.resolve([]),
        workers: () => Promise.resolve({ coordinator: emptySeat, helper: emptySeat, reviewer: emptySeat }),
        template: () => Promise.resolve(null),
        assignment: () => Promise.resolve(undefined),
      },
      run: () => Promise.resolve({ ok: false, stderr: "" }),
    }),
    agents: new AgentsService({
      readHost: () => Promise.resolve(null),
      pluginOf: () => Promise.resolve({ installed: false, version: null }),
      canInstallPlugin: () => false,
      installPlugin: () => Promise.resolve(),
      keychainAvailable: () => false,
      readKey: () => null,
      saveKey: () => undefined,
      removeKey: () => undefined,
    }),
    ...overrides,
  };
};
