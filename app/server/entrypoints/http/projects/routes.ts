import type { FastifyInstance } from "fastify";
import { API_PATHS, HTTP_STATUS } from "../../../../contracts/api.js";
import type { AddProjectResponse, FoundProjectsResponse } from "../../../../contracts/projects.js";
import { PROJECT_PATHS } from "../../../../contracts/projects.js";
import { FolderRequestError } from "../../../application/projects/project-commands.js";
import type { HttpArea } from "../area.js";

const textField = (body: unknown, name: string): string => {
  const value = (body ?? {}) as Record<string, unknown>;
  if (typeof value[name] !== "string") throw new FolderRequestError(`${name} is required`);
  return value[name];
};

export const projectsArea: HttpArea = {
  id: "projects",
  register(app: FastifyInstance, services) {
    app.get(API_PATHS.projects, async () => services.projects.refreshed());
    app.get(API_PATHS.plugin, async () => services.plugin.locate());
    app.get<{ Querystring: { path?: string } }>(PROJECT_PATHS.folders, async (request) => services.projectCommands.folders(request.query.path));
    app.get(PROJECT_PATHS.found, async (): Promise<FoundProjectsResponse> => ({ projects: await services.projectCommands.found() }));
    app.post(PROJECT_PATHS.add, async (request): Promise<AddProjectResponse> => ({ project: await services.projectCommands.add(textField(request.body, "path")) }));
    app.post(PROJECT_PATHS.remove, async (request, reply) => {
      await services.projectCommands.remove(textField(request.body, "projectId"));
      return reply.code(HTTP_STATUS.noContent).send();
    });
  },
};
