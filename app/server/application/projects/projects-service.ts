import { EVENT_TYPES } from "../../../contracts/events.js";
import type { ProjectsResponse, ProjectSummary } from "../../../contracts/projects.js";
import { PROJECT_STATES } from "../../../contracts/projects.js";
import { toProjectSummary } from "../../domain/project.js";
import { parseProjectList } from "../../domain/project-list.js";
import type { EventHub } from "../event-hub.js";
import type { ChangeWatcher, Logger, ProjectListSource, ProjectProbe, Unwatch } from "../ports.js";

/** What the screens read about projects. */
export interface ProjectsQuery {
  list(): ProjectsResponse;
}

/** The list as the projects screen reads it: with each folder checked again first. */
export interface ProjectsList extends ProjectsQuery {
  refreshed(): Promise<ProjectsResponse>;
}

interface Dependencies {
  readonly list: ProjectListSource;
  readonly probe: ProjectProbe;
  readonly watcher: ChangeWatcher;
  readonly events: EventHub;
  readonly logger: Logger;
  readonly now: () => Date;
}

/**
 * The person's projects, read from their project list, and a watch on each project's records that
 * publishes every change. The list itself is watched too, so a project added or removed shows at once.
 */
export class ProjectsService implements ProjectsQuery {
  readonly #deps: Dependencies;
  readonly #projectWatches = new Map<string, Unwatch>();
  #listWatch: Unwatch | undefined;
  #projects: readonly ProjectSummary[] = [];

  constructor(deps: Dependencies) {
    this.#deps = deps;
  }

  async start(): Promise<void> {
    await this.#reload();
    this.#listWatch = await this.#deps.watcher.watchFile(this.#deps.list.location, () => {
      void this.#reloadAndAnnounce();
    });
  }

  async stop(): Promise<void> {
    await this.#listWatch?.();
    await Promise.all([...this.#projectWatches.values()].map((unwatch) => unwatch()));
    this.#projectWatches.clear();
  }

  list(): ProjectsResponse {
    return { listPath: this.#deps.list.location, projects: this.#projects };
  }

  /** Reads the list and checks each folder again, so a folder deleted since shows as missing. */
  async refreshed(): Promise<ProjectsResponse> {
    await this.#reload();
    return this.list();
  }

  async #reloadAndAnnounce(): Promise<void> {
    try {
      await this.#reload();
      this.#deps.events.publish({ type: EVENT_TYPES.projectsChanged, at: this.#deps.now().toISOString() });
    } catch (error) {
      this.#deps.logger.error({ err: error, list: this.#deps.list.location }, "reloading the project list failed");
    }
  }

  async #reload(): Promise<void> {
    const text = (await this.#deps.list.read()) ?? "";
    const paths = parseProjectList(text);
    const projects = await Promise.all(
      paths.map(async (path) => toProjectSummary(path, await this.#deps.probe.stateOf(path))),
    );
    this.#projects = projects;
    await this.#syncWatches(projects);
  }

  async #syncWatches(projects: readonly ProjectSummary[]): Promise<void> {
    const wanted = new Map(
      projects.filter((project) => project.state === PROJECT_STATES.ready).map((project) => [project.id, project]),
    );
    for (const [id, unwatch] of this.#projectWatches) {
      if (wanted.has(id)) continue;
      this.#projectWatches.delete(id);
      await unwatch();
    }
    for (const [id, project] of wanted) {
      if (this.#projectWatches.has(id)) continue;
      const unwatch = await this.#deps.watcher.watchProject(project.path, (paths) => {
        this.#deps.events.publish({
          type: EVENT_TYPES.recordsChanged,
          projectId: id,
          paths,
          at: this.#deps.now().toISOString(),
        });
      });
      this.#projectWatches.set(id, unwatch);
    }
  }
}
