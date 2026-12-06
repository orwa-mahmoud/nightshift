import type { FastifyInstance } from "fastify";
import { API_PATHS } from "../../../../contracts/api.js";
import type { HttpArea } from "../area.js";

export const projectsArea: HttpArea = {
  id: "projects",
  register(app: FastifyInstance, services) {
    app.get(API_PATHS.projects, async () => services.projects.list());
    app.get(API_PATHS.plugin, async () => services.plugin.locate());
  },
};
