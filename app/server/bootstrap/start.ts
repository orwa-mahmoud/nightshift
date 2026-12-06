import { randomBytes } from "node:crypto";
import type { AddressInfo } from "node:net";
import type { FastifyBaseLogger, FastifyInstance, FastifyServerOptions } from "fastify";
import { AUTH } from "../../contracts/api.js";
import type { PluginStatus } from "../../contracts/plugin.js";
import { EventHub } from "../application/event-hub.js";
import { HistoryService } from "../application/history/history-service.js";
import type { Logger } from "../application/ports.js";
import { ProjectsService } from "../application/projects/projects-service.js";
import { RunsService } from "../application/runs/runs-service.js";
import { SettingsService } from "../application/settings/settings-service.js";
import { appFolderStore } from "../infrastructure/app-folder-store.js";
import { CatalogBridge } from "../application/chat/catalog-bridge.js";
import { AgentsService } from "../application/agents/agents-service.js";
import { agentPorts } from "../infrastructure/agents/agent-ports.js";
import { ChatService } from "../application/chat/chat-service.js";
import type { ChatConnector } from "../application/chat/ports.js";
import { claudeConnector } from "../infrastructure/chat/claude-connector.js";
import { fileSessionStore } from "../infrastructure/chat/session-store.js";
import { CHAT_HOSTS, CHAT_PATHS, type ChatHost } from "../../contracts/chat.js";
import { PROJECT_STATES } from "../../contracts/projects.js";
import { configureHttpApp, createHttpApp } from "../entrypoints/http/server.js";
import { historyRecords } from "../infrastructure/history-records.js";
import { nsShiftControl } from "../infrastructure/ns-shift-control.js";
import { recordWatcher } from "../infrastructure/record-watcher.js";
import { fileSystemRunReader } from "../infrastructure/run-store.js";
import { type AppConfig, LISTEN_HOST, PORT_ATTEMPTS } from "../infrastructure/config.js";
import { pluginLocator } from "../infrastructure/plugin-locator.js";
import { fileSystemProjectProbe } from "../infrastructure/project-probe.js";
import { projectListFile } from "../infrastructure/project-list-file.js";

const isChatHost = (value: string): value is ChatHost => (Object.values(CHAT_HOSTS) as string[]).includes(value);

const KEY_BYTES = 32;

export interface RunningApp {
  readonly url: string;
  readonly openUrl: string;
  readonly port: number;
  readonly key: string;
  readonly plugin: PluginStatus;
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
  throw new Error(`no free port from ${firstPort} on ${LISTEN_HOST}`);
};

const asLogger = (log: FastifyBaseLogger): Logger => ({
  info: (context, message) => log.info(context, message),
  warn: (context, message) => log.warn(context, message),
  error: (context, message) => log.error(context, message),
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
    connectors: options.connectors ?? [claudeConnector()],
    store: fileSessionStore(config.appFolder),
    events,
    logger,
    now: () => new Date(),
    folderFor: (projectId) => {
      if (projectId === null) return { path: config.home, name: null };
      const project = projects.list().projects.find((candidate) => candidate.id === projectId && candidate.state === PROJECT_STATES.ready);
      return project === undefined ? undefined : { path: project.path, name: project.name };
    },
    mcpUrlFor: (sessionId) => `http://${LISTEN_HOST}:${port}${CHAT_PATHS.mcp(sessionId)}`,
    environmentFor: (host) => agents.environmentFor(host),
  });

  const history = new HistoryService(projects, historyRecords(logger));

  const runs = new RunsService({ projects, reader: fileSystemRunReader, control: nsShiftControl(plugin, logger, (host) => (isChatHost(host) ? agents.environmentFor(host) : {})) });

  await configureHttpApp(app, {
    key,
    port: () => port,
    uiRoot: config.uiRoot,
    services: { projects, plugin, events, settings: new SettingsService(appFolderStore(config.appFolder), logger), chat, bridge, history, agents, runs },
  });
  await projects.start();
  await chat.load();
  try {
    port = await listen(app, config.port);
  } catch (error) {
    await projects.stop();
    throw error;
  }
  const url = `http://${LISTEN_HOST}:${port}`;
  return {
    url,
    openUrl: `${url}/?${AUTH.queryParam}=${key}`,
    port,
    key,
    plugin: await plugin.locate(),
    async close() {
      await chat.stopAll();
      await projects.stop();
      await app.close();
    },
  };
};
