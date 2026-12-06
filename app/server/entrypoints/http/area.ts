import type { FastifyInstance } from "fastify";
import type { EventHub } from "../../application/event-hub.js";
import type { HistoryQuery } from "../../application/history/history-service.js";
import type { PluginLocator } from "../../application/ports.js";
import type { ProjectsList } from "../../application/projects/projects-service.js";
import type { RunsApi } from "../../application/runs/runs-service.js";
import type { PlansService } from "../../application/plans/plans-service.js";
import type { SettingsService } from "../../application/settings/settings-service.js";
import type { CatalogBridge } from "../../application/chat/catalog-bridge.js";
import type { ChatService } from "../../application/chat/chat-service.js";
import type { AgentsService } from "../../application/agents/agents-service.js";
import type { Scheduler } from "../../application/schedules/scheduler.js";
import type { ScheduleCommands } from "../../application/schedules/schedule-commands.js";
import type { ProjectCommands } from "../../application/projects/project-commands.js";

/** What every record area's routes can use. Each later area adds its own service here. */
export interface AreaServices {
  readonly projects: ProjectsList;
  readonly plugin: PluginLocator;
  readonly events: EventHub;
  readonly settings: SettingsService;
  readonly chat: ChatService;
  readonly bridge: CatalogBridge;
  readonly agents: AgentsService;
  readonly scheduler: Scheduler;
  readonly schedules: ScheduleCommands;
  readonly projectCommands: ProjectCommands;
  readonly history: HistoryQuery;
  readonly runs: RunsApi;
  readonly plans: PlansService;
}

/** One record area's HTTP routes, registered from the list in `areas.ts`. */
export interface HttpArea {
  readonly id: string;
  register(app: FastifyInstance, services: AreaServices): void;
}
