import type { PluginStatus } from "../../contracts/plugin.js";
import type { ProjectState } from "../../contracts/projects.js";

export interface Logger {
  info(context: object, message: string): void;
  warn(context: object, message: string): void;
  error(context: object, message: string): void;
}

/** The person's project list file. `undefined` when the file does not exist yet. */
export interface ProjectListSource {
  readonly location: string;
  read(): Promise<string | undefined>;
}

export interface ProjectProbe {
  stateOf(path: string): Promise<ProjectState>;
}

/** One batch of changed paths, relative to the watched project folder. */
export type ChangeListener = (paths: readonly string[]) => void;

export interface Unwatch {
  (): Promise<void>;
}

export interface ChangeWatcher {
  /** Watches one file. */
  watchFile(path: string, onChange: () => void): Promise<Unwatch>;
  /** Watches one folder's own entries, and waits for it to appear when it does not exist yet. */
  watchFolder(path: string, onChange: () => void): Promise<Unwatch>;
  /** Watches a project's Nightshift records. */
  watchProject(projectPath: string, onChange: ChangeListener): Promise<Unwatch>;
}

export interface PluginLocator {
  locate(): Promise<PluginStatus>;
}
