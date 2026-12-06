import type { FastifyInstance } from "fastify";
import type { EventHub } from "../../application/event-hub.js";
import type { PluginLocator } from "../../application/ports.js";
import type { ProjectsQuery } from "../../application/projects/projects-service.js";
import type { PlansService } from "../../application/plans/plans-service.js";
import type { SettingsService } from "../../application/settings/settings-service.js";

/** What every record area's routes can use. Each later area adds its own service here. */
export interface AreaServices {
  readonly projects: ProjectsQuery;
  readonly plugin: PluginLocator;
  readonly events: EventHub;
  readonly settings: SettingsService;
  readonly plans: PlansService;
}

/** One record area's HTTP routes, registered from the list in `areas.ts`. */
export interface HttpArea {
  readonly id: string;
  register(app: FastifyInstance, services: AreaServices): void;
}
