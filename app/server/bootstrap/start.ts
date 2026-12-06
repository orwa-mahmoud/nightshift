import { randomBytes } from "node:crypto";
import type { AddressInfo } from "node:net";
import type { FastifyBaseLogger, FastifyInstance, FastifyServerOptions } from "fastify";
import { AUTH } from "../../contracts/api.js";
import type { PluginStatus } from "../../contracts/plugin.js";
import { EventHub } from "../application/event-hub.js";
import type { Logger } from "../application/ports.js";
import { ProjectsService } from "../application/projects/projects-service.js";
import { RunsService } from "../application/runs/runs-service.js";
import { SettingsService } from "../application/settings/settings-service.js";
import { appFolderStore } from "../infrastructure/app-folder-store.js";
import { configureHttpApp, createHttpApp } from "../entrypoints/http/server.js";
import { nsShiftControl } from "../infrastructure/ns-shift-control.js";
import { recordWatcher } from "../infrastructure/record-watcher.js";
import { fileSystemRunReader } from "../infrastructure/run-store.js";
import { type AppConfig, LISTEN_HOST, PORT_ATTEMPTS } from "../infrastructure/config.js";
import { pluginLocator } from "../infrastructure/plugin-locator.js";
import { fileSystemProjectProbe } from "../infrastructure/project-probe.js";
import { projectListFile } from "../infrastructure/project-list-file.js";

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

  const settings = new SettingsService(appFolderStore(config.appFolder), logger);
  const runs = new RunsService({ projects, reader: fileSystemRunReader, control: nsShiftControl(plugin, logger) });
  await configureHttpApp(app, { key, port: () => port, uiRoot: config.uiRoot, services: { projects, plugin, events, settings, runs } });
  await projects.start();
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
      await projects.stop();
      await app.close();
    },
  };
};
