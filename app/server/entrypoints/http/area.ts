import type { FastifyInstance } from "fastify";
import type { EventHub } from "../../application/event-hub.js";
import type { PluginLocator } from "../../application/ports.js";
import type { ProjectsQuery } from "../../application/projects/projects-service.js";

/** What every record area's routes can use. Each later area adds its own service here. */
export interface AreaServices {
  readonly projects: ProjectsQuery;
  readonly plugin: PluginLocator;
  readonly events: EventHub;
}

/** One record area's HTTP routes, registered from the list in `areas.ts`. */
export interface HttpArea {
  readonly id: string;
  register(app: FastifyInstance, services: AreaServices): void;
}
