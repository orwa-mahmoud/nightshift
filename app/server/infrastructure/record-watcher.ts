import { type FSWatcher, watch } from "node:fs";
import { mkdir, readdir } from "node:fs/promises";
import { basename, dirname, join, relative, sep } from "node:path";
import type { ChangeListener, ChangeWatcher, Logger, Unwatch } from "../application/ports.js";
import { CHANGE_BATCH_MS, NIGHTSHIFT_FOLDER, RECORD_FOLDERS } from "./config.js";
import { compareText } from "../domain/text.js";

const WILDCARD = "*";

/** Collects changed paths and hands them on once the burst is over. */
const batcher = (onFlush: (paths: readonly string[]) => void) => {
  let pending = new Set<string>();
  let timer: NodeJS.Timeout | undefined;
  return {
    add(path: string) {
      pending.add(path);
      if (timer !== undefined) return;
      timer = setTimeout(() => {
        timer = undefined;
        const paths = [...pending].sort(compareText);
        pending = new Set();
        onFlush(paths);
      }, CHANGE_BATCH_MS);
    },
    cancel() {
      if (timer !== undefined) clearTimeout(timer);
    },
  };
};

const subfolders = async (folder: string): Promise<string[]> => {
  try {
    return (await readdir(folder, { withFileTypes: true })).filter((entry) => entry.isDirectory()).map((entry) => entry.name);
  } catch (error) {
    if (error instanceof Error && "code" in error && (error.code === "ENOENT" || error.code === "ENOTDIR")) return [];
    throw error;
  }
};

/** The record folders under a `.nightshift/` folder that exist now, with `*` expanded to each subfolder. */
export const expandRecordFolders = async (root: string, patterns: readonly string[]): Promise<string[]> => {
  const found = new Set<string>();
  for (const pattern of patterns) {
    let current = [root];
    for (const part of pattern === "" ? [] : pattern.split("/")) {
      const next: string[] = [];
      for (const folder of current) {
        const names = await subfolders(folder);
        if (part === WILDCARD) next.push(...names.map((name) => join(folder, name)));
        else if (names.includes(part)) next.push(join(folder, part));
      }
      current = next;
    }
    for (const folder of current) found.add(folder);
  }
  return [...found].sort(compareText);
};

const isMissing = (error: unknown): boolean => error instanceof Error && "code" in error && error.code === "ENOENT";

/** One folder that may not exist yet: its parent is watched until it appears. */
class FolderWatch {
  readonly #path: string;
  readonly #logger: Logger;
  readonly #batch: ReturnType<typeof batcher>;
  #watcher: FSWatcher | undefined;
  #closed = false;

  constructor(path: string, onChange: () => void, logger: Logger) {
    this.#path = path;
    this.#logger = logger;
    this.#batch = batcher(() => { onChange(); });
  }

  async attach(): Promise<void> {
    if (this.#closed) return;
    this.#watcher?.close();
    try {
      this.#watcher = this.#watch(this.#path, () => { this.#batch.add(this.#path); });
      return;
    } catch (error) {
      if (!isMissing(error)) throw new Error(`watching ${this.#path} failed`, { cause: error });
    }
    // The folder does not exist yet: watch its parent, made if need be, and attach once it appears.
    const parent = dirname(this.#path);
    await mkdir(parent, { recursive: true });
    this.#watcher = this.#watch(parent, (changed) => { this.#onParentChange(changed); });
  }

  close(): Promise<void> {
    this.#closed = true;
    this.#batch.cancel();
    this.#watcher?.close();
    return Promise.resolve();
  }

  #watch(folder: string, onChange: (changed: string | null) => void): FSWatcher {
    const watcher = watch(folder, (_event, changed) => { onChange(changed); });
    watcher.on("error", (error) => { this.#logger.error({ err: error, folder }, "watching a folder failed"); });
    return watcher;
  }

  #onParentChange(changed: string | null): void {
    if (changed !== basename(this.#path)) return;
    this.#batch.add(this.#path);
    this.attach().catch((error: unknown) => { this.#logger.error({ err: error, folder: this.#path }, "watching a folder failed"); });
  }
}

/** A project's record folders, each watched on its own; the set is worked out again when one changes. */
class ProjectWatch {
  readonly #projectPath: string;
  readonly #root: string;
  readonly #logger: Logger;
  readonly #batch: ReturnType<typeof batcher>;
  readonly #watchers = new Map<string, FSWatcher>();
  #closed = false;
  #refreshing: Promise<void> = Promise.resolve();

  constructor(projectPath: string, onChange: ChangeListener, logger: Logger) {
    this.#projectPath = projectPath;
    this.#root = join(projectPath, NIGHTSHIFT_FOLDER);
    this.#logger = logger;
    this.#batch = batcher(onChange);
  }

  refresh(): void {
    this.#refreshing = this.#refreshing
      .then(() => this.#update())
      .catch((error: unknown) => { this.#logger.error({ err: error, project: this.#projectPath }, "working out the record folders failed"); });
  }

  async settled(): Promise<void> {
    await this.#refreshing;
  }

  async close(): Promise<void> {
    this.#closed = true;
    this.#batch.cancel();
    await this.#refreshing;
    for (const watcher of this.#watchers.values()) watcher.close();
    this.#watchers.clear();
  }

  async #update(): Promise<void> {
    if (this.#closed) return;
    const wanted = new Set(await expandRecordFolders(this.#root, RECORD_FOLDERS));
    for (const [folder, watcher] of this.#watchers) {
      if (wanted.has(folder)) continue;
      watcher.close();
      this.#watchers.delete(folder);
    }
    for (const folder of wanted) if (!this.#watchers.has(folder)) this.#watch(folder);
  }

  #watch(folder: string): void {
    try {
      const watcher = watch(folder, (_event, changed) => { this.#onChange(folder, changed); });
      watcher.on("error", (error) => { this.#onError(folder, watcher, error); });
      this.#watchers.set(folder, watcher);
    } catch (error) {
      if (!isMissing(error)) this.#logger.error({ err: error, folder }, "watching a record folder failed");
    }
  }

  #onChange(folder: string, changed: string | null): void {
    const path = changed === null ? folder : join(folder, changed);
    this.#batch.add(relative(this.#projectPath, path).split(sep).join("/"));
    this.refresh();
  }

  #onError(folder: string, watcher: FSWatcher, error: Error): void {
    this.#logger.error({ err: error, folder }, "watching a record folder failed");
    watcher.close();
    this.#watchers.delete(folder);
  }
}

/**
 * Watches only the folders where Nightshift keeps records, one folder at a time, never a whole tree:
 * a project's `.nightshift/` can hold saved evidence with hundreds of thousands of files. When a
 * folder appears or goes, the set is worked out again, so a new run is watched as soon as it exists.
 */
export const recordWatcher = (logger: Logger): ChangeWatcher => ({
  watchFile(path, onChange): Promise<Unwatch> {
    const folder = dirname(path);
    const name = basename(path);
    const batch = batcher(() => { onChange(); });
    let watcher: FSWatcher | undefined;
    try {
      watcher = watch(folder, (_event, changed) => {
        if (changed === null || changed === name) batch.add(name);
      });
      watcher.on("error", (error) => { logger.error({ err: error, path }, "watching the project list failed"); });
    } catch (error) {
      if (!isMissing(error)) return Promise.reject(new Error(`watching ${folder} failed`, { cause: error }));
      logger.warn({ folder }, "the project list's folder does not exist yet; restart the app once Nightshift has created it");
    }
    return Promise.resolve(() => {
      batch.cancel();
      watcher?.close();
      return Promise.resolve();
    });
  },

  async watchFolder(path, onChange): Promise<Unwatch> {
    const watch = new FolderWatch(path, onChange, logger);
    await watch.attach();
    return () => watch.close();
  },

  async watchProject(projectPath, onChange: ChangeListener): Promise<Unwatch> {
    const watch = new ProjectWatch(projectPath, onChange, logger);
    watch.refresh();
    await watch.settled();
    return () => watch.close();
  },
});
