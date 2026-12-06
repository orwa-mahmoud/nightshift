import type { FolderListing, FoundProject, ProjectSummary } from "../../../contracts/projects.js";
import { PROJECT_STATES } from "../../../contracts/projects.js";
import { FolderRequestError, listedPathOf, resolveFolder } from "../../domain/folders.js";
import { projectNameOf, toProjectSummary } from "../../domain/project.js";
import type { ProjectProbe } from "../ports.js";
import type { ProjectsQuery } from "./projects-service.js";

/** Reads folders for the picker. It lists; it never writes. */
export interface FolderBrowser {
  list(path: string): Promise<Omit<FolderListing, "home">>;
}

/** The plugin's `ns projects`, which owns the person's project list. */
export interface ProjectListCommand {
  /** Runs `ns` and returns what it printed. */
  run(args: readonly string[]): Promise<string>;
}

interface Dependencies {
  readonly home: string;
  readonly folders: FolderBrowser;
  readonly list: ProjectListCommand;
  readonly probe: ProjectProbe;
  readonly projects: ProjectsQuery;
}

export { FolderRequestError };

/** The plugin is not installed, so `ns projects` cannot run. */
export class PluginMissingError extends Error {
  constructor() {
    super("the Nightshift plugin is not installed, so the project list cannot change");
    this.name = "PluginMissingError";
  }
}

/**
 * Adds and removes projects through `ns projects`, so the list keeps one writer, and serves the
 * folder picker: a browser cannot hand over a real path, so the server lists folders instead.
 */
export class ProjectCommands {
  readonly #deps: Dependencies;

  constructor(deps: Dependencies) {
    this.#deps = deps;
  }

  async folders(path: string | undefined): Promise<FolderListing> {
    const folder = resolveFolder(path ?? this.#deps.home, this.#deps.home);
    return { ...(await this.#deps.folders.list(folder)), home: this.#deps.home };
  }

  /** Adds a folder to the list; one without Nightshift joins as not set up, ready for its setup. */
  async add(path: string): Promise<ProjectSummary> {
    const folder = resolveFolder(path, this.#deps.home);
    const state = await this.#deps.probe.stateOf(folder);
    if (state === PROJECT_STATES.missing) throw new FolderRequestError(`there is no folder at ${folder}`);
    const printed = await this.#deps.list.run(["projects", "add", folder]);
    return toProjectSummary(listedPathOf(printed) ?? folder, state);
  }

  /**
   * The Nightshift projects Claude Code, Codex and Cursor have worked in that the list does not
   * hold yet, from `ns projects found`, which reads those agents' own records of their folders.
   */
  async found(): Promise<FoundProject[]> {
    const printed = await this.#deps.list.run(["projects", "found"]);
    return printed
      .split("\n")
      .map((line) => line.trim())
      .filter((path) => path !== "")
      .map((path) => ({ name: projectNameOf(path), path }));
  }

  /** Takes a project off the list; its folder and records stay as they are. */
  async remove(projectId: string): Promise<void> {
    const project = this.#deps.projects.list().projects.find((candidate) => candidate.id === projectId);
    if (project === undefined) throw new FolderRequestError(`no project ${projectId} is on the list`);
    await this.#deps.list.run(["projects", "remove", project.path]);
  }
}
