import { mkdir } from "node:fs/promises";
import { randomBytes } from "node:crypto";
import type { AddressInfo } from "node:net";
import type { FastifyBaseLogger, FastifyInstance, FastifyServerOptions } from "fastify";
import { AUTH } from "../../contracts/api.js";
import type { PluginStatus } from "../../contracts/plugin.js";
import { EventHub } from "../application/event-hub.js";
import { HistoryService } from "../application/history/history-service.js";
import type { Logger } from "../application/ports.js";
import { PlansService } from "../application/plans/plans-service.js";
import { ProjectsService } from "../application/projects/projects-service.js";
import { RunsService } from "../application/runs/runs-service.js";
import { SettingsService } from "../application/settings/settings-service.js";
import { appFolderStore } from "../infrastructure/app-folder-store.js";
import { CatalogBridge } from "../application/chat/catalog-bridge.js";
import { AgentsService } from "../application/agents/agents-service.js";
import { agentPorts } from "../infrastructure/agents/agent-ports.js";
import { Scheduler } from "../application/schedules/scheduler.js";
import { scheduleLauncher } from "../application/schedules/launcher.js";
import { ScheduleCommands } from "../application/schedules/schedule-commands.js";
import { readRuns, scheduleStore } from "../infrastructure/schedule-store.js";
import { EVENT_TYPES } from "../../contracts/events.js";
import { join } from "node:path";
import { ChatService } from "../application/chat/chat-service.js";
import type { ChatConnector } from "../application/chat/ports.js";
import { antigravityConnector } from "../infrastructure/chat/antigravity-connector.js";
import { claudeConnector } from "../infrastructure/chat/claude-connector.js";
import { codexConnector } from "../infrastructure/chat/codex-connector.js";
import { cursorConnector } from "../infrastructure/chat/cursor-connector.js";
import { fileSessionStore } from "../infrastructure/chat/session-store.js";
import { CHAT_HOSTS, CHAT_PATHS, type ChatHost } from "../../contracts/chat.js";
import { PROJECT_STATES } from "../../contracts/projects.js";
import { configureHttpApp, createHttpApp } from "../entrypoints/http/server.js";
import { historyRecords } from "../infrastructure/history-records.js";
import { nsShiftControl } from "../infrastructure/ns-shift-control.js";
import { recordWatcher } from "../infrastructure/record-watcher.js";
import { fileSystemRunReader } from "../infrastructure/run-store.js";
import { fileSystemTimelineReader } from "../infrastructure/timeline-store.js";
import { gitDiffReader } from "../infrastructure/git-diff.js";
import { TimelineLive } from "../application/runs/timeline-live.js";
import { CHAT_IDLE_STOP_MS, LISTEN_HOST, PORT_ATTEMPTS, type AppConfig, userFolderEnvOf } from "../infrastructure/config.js";
import { planRecords } from "../infrastructure/plans/read-records.js";
import { runPlanCommand } from "../infrastructure/plans/run-ns.js";
import { pluginLocator } from "../infrastructure/plugin-locator.js";
import { fileSystemProjectProbe } from "../infrastructure/project-probe.js";
import { projectListFile } from "../infrastructure/project-list-file.js";
import { PluginMissingError, ProjectCommands } from "../application/projects/project-commands.js";
import { nsRunner } from "../infrastructure/ns-runner.js";
import { fileSystemFolderBrowser } from "../infrastructure/folder-browser.js";

const isChatHost = (value: string): value is ChatHost => (Object.values(CHAT_HOSTS) as string[]).includes(value);

const KEY_BYTES = 32;

export interface RunningApp {
  readonly url: string;
  readonly openUrl: string;
  readonly port: number;
  readonly key: string;
  readonly plugin: PluginStatus;
  /** The scheduled prompt runs that closing the app will stop, by schedule name. */
  runningScheduledPrompts(): string[];
  close(): Promise<void>;
}

const isAddressInUse = (error: unknown): boolean =>
  error instanceof Error && "code" in error && error.code === "EADDRINUSE";

/** Listens on the first free port from the configured one, then on any port the system offers. */
const listen = async (app: FastifyInstance, firstPort: number): Promise<number> => {
  const candidates = firstPort === 0 ? [0] : [...Array.from({ length: PORT_ATTEMPTS }, (_, i) => firstPort + i), 0];
  for (const port of candidates) {
    try {
      await app.listen({ host: LISTEN_HOST, port });
      return (app.server.address() as AddressInfo).port;
    } catch (error) {
      if (!isAddressInUse(error)) throw error;
    }
  }
  throw new Error(`no free port from ${String(firstPort)} on ${LISTEN_HOST}`);
};

const asLogger = (log: FastifyBaseLogger): Logger => ({
  info: (context, message) => { log.info(context, message); },
  warn: (context, message) => { log.warn(context, message); },
  error: (context, message) => { log.error(context, message); },
});

export const startApp = async (
  config: AppConfig,
  options: {
    readonly logger?: FastifyServerOptions["logger"];
    readonly env?: Readonly<Record<string, string | undefined>>;
    /** The chat agents; the installed CLIs unless a test supplies its own. */
    readonly connectors?: readonly ChatConnector[];
  } = {},
): Promise<RunningApp> => {
  const key = randomBytes(KEY_BYTES).toString("base64url");
  let port = config.port;
  const app = createHttpApp(options.logger ?? true);
  const logger = asLogger(app.log);
  const events = new EventHub();
  const plugin = pluginLocator(options.env ?? process.env, config.home);
  const userFolderEnv = userFolderEnvOf(options.env ?? process.env);
  const projects = new ProjectsService({
    list: projectListFile(config.projectListPath),
    probe: fileSystemProjectProbe,
    watcher: recordWatcher(logger),
    events,
    logger,
    now: () => new Date(),
  });

  const bridge = new CatalogBridge(events);
  const agents = new AgentsService(agentPorts({ home: config.home, plugin, logger }));
  const chat = new ChatService({
    connectors: options.connectors ?? [claudeConnector(), codexConnector(), cursorConnector(), antigravityConnector()],
    store: fileSessionStore(config.appFolder),
    events,
    logger,
    now: () => new Date(),
    folderFor: (projectId) => {
      if (projectId === null) return { path: config.home, name: null };
      // A project not set up yet still has a folder: its setup session works there.
      const project = projects.list().projects.find((candidate) => candidate.id === projectId && candidate.state !== PROJECT_STATES.missing);
      return project === undefined ? undefined : { path: project.path, name: project.name };
    },
    mcpUrlFor: (sessionId) => `http://${LISTEN_HOST}:${String(port)}${CHAT_PATHS.mcp(sessionId)}`,
    environmentFor: (host) => agents.environmentFor(host),
    idleStopMs: CHAT_IDLE_STOP_MS,
    setTimer: (callback, ms) => {
      const timer = setTimeout(callback, ms);
      return () => { clearTimeout(timer); };
    },
  });

  const history = new HistoryService(projects, historyRecords(logger));

  const runs = new RunsService({
    projects,
    reader: fileSystemRunReader,
    timeline: fileSystemTimelineReader,
    git: gitDiffReader,
    control: nsShiftControl(plugin, logger, (host) => (isChatHost(host) ? agents.environmentFor(host) : {})),
  });
  const timeline = new TimelineLive({ projects, runs: fileSystemRunReader, timeline: fileSystemTimelineReader, events, logger, now: () => new Date() });

  const schedulesStore = scheduleStore({
    projectPaths: () => projects.list().projects.filter((project) => project.state === PROJECT_STATES.ready).map((project) => project.path),
    userFolder: config.userFolder,
    home: config.home,
    plugin,
    env: userFolderEnv,
  });
  const scheduler = new Scheduler(
    schedulesStore,
    scheduleLauncher({ chat, events, runs }),
    {
      now: () => new Date(),
      setTimer: (callback, ms) => {
        const timer = setTimeout(callback, ms);
        return () => { clearTimeout(timer); };
      },
      zone: Intl.DateTimeFormat().resolvedOptions().timeZone,
    },
    logger,
  );
  const schedules = new ScheduleCommands(
    { ns: (place, args) => schedulesStore.ns(place, args), runs: (place, id) => readRuns(join(schedulesStore.folderOf(place), "runs", id)) },
    scheduler,
    projects,
  );

  const projectCommands = new ProjectCommands({
    home: config.home,
    folders: fileSystemFolderBrowser,
    probe: fileSystemProjectProbe,
    projects,
    list: {
      run: async (args) => {
        const status = await plugin.locate();
        if (!status.installed) throw new PluginMissingError();
        return (await nsRunner(status.root)(args, { cwd: config.home, env: userFolderEnv })).stdout;
      },
    },
  });

  const plans = new PlansService({ projects, plugin, logger, records: planRecords, run: runPlanCommand });

  await configureHttpApp(app, {
    key,
    port: () => port,
    uiRoot: config.uiRoot,
    services: { projects, plugin, events, settings: new SettingsService(appFolderStore(config.appFolder), logger), chat, bridge, history, agents, runs, scheduler, schedules, plans, projectCommands },
  });
  // The person's Nightshift folder holds the project list and the app's own folder; it exists before
  // anything watches it, so the first project added from the app shows at once.
  await mkdir(config.userFolder, { recursive: true });
  await projects.start();
  await timeline.start();
  await chat.load();
  await scheduler.start();
  const reloadSchedules = (): void => {
    scheduler
      .reload()
      .then(() => { events.publish({ type: EVENT_TYPES.schedulesChanged, at: new Date().toISOString() }); })
      .catch((error: unknown) => { logger.error({ err: error }, "reading the schedules again failed"); });
  };
  const unsubscribeSchedules = events.subscribe((event) => {
    if (event.type === EVENT_TYPES.projectsChanged) reloadSchedules();
    if (event.type === EVENT_TYPES.recordsChanged && event.paths.some((path) => path.startsWith(".nightshift/schedules"))) reloadSchedules();
  });
  const unwatchPersonSchedules = await recordWatcher(logger).watchFolder(schedulesStore.folderOf({ scope: "person", projectPath: null }), reloadSchedules);
  try {
    port = await listen(app, config.port);
  } catch (error) {
    await timeline.stop();
    await projects.stop();
    throw error;
  }
  const url = `http://${LISTEN_HOST}:${String(port)}`;
  return {
    url,
    openUrl: `${url}/?${AUTH.queryParam}=${key}`,
    port,
    key,
    plugin: await plugin.locate(),
    runningScheduledPrompts: () => scheduler.runningPromptNames(),
    async close() {
      await timeline.stop();
      unsubscribeSchedules();
      await unwatchPersonSchedules();
      await scheduler.stop();
      await chat.stopAll();
      await projects.stop();
      await app.close();
    },
  };
};
