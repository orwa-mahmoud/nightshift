import { type FSWatcher, watch } from "node:fs";
import { mkdir, readdir } from "node:fs/promises";
import { basename, dirname, join, relative, sep } from "node:path";
import type { ChangeListener, ChangeWatcher, Logger, Unwatch } from "../application/ports.js";
import { CHANGE_BATCH_MS, NIGHTSHIFT_FOLDER, RECORD_FOLDERS } from "./config.js";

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
        const paths = [...pending].sort();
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
  return [...found].sort();
};

const isMissing = (error: unknown): boolean => error instanceof Error && "code" in error && error.code === "ENOENT";

/**
 * Watches only the folders where Nightshift keeps records, one folder at a time, never a whole tree:
 * a project's `.nightshift/` can hold saved evidence with hundreds of thousands of files. When a
 * folder appears or goes, the set is worked out again, so a new run is watched as soon as it exists.
 */
export const recordWatcher = (logger: Logger): ChangeWatcher => ({
  async watchFile(path, onChange): Promise<Unwatch> {
    const folder = dirname(path);
    const name = basename(path);
    const batch = batcher(() => onChange());
    let watcher: FSWatcher | undefined;
    try {
      watcher = watch(folder, (_event, changed) => {
        if (changed === null || changed.toString() === name) batch.add(name);
      });
      watcher.on("error", (error) => logger.error({ err: error, path }, "watching the project list failed"));
    } catch (error) {
      if (!isMissing(error)) throw new Error(`watching ${folder} failed`, { cause: error });
      logger.warn({ folder }, "the project list's folder does not exist yet; restart the app once Nightshift has created it");
    }
    return async () => {
      batch.cancel();
      watcher?.close();
    };
  },

  async watchFolder(path, onChange): Promise<Unwatch> {
    const batch = batcher(() => onChange());
    let watcher: FSWatcher | undefined;
    let closed = false;
    const attach = async (): Promise<void> => {
      if (closed) return;
      watcher?.close();
      try {
        watcher = watch(path, () => batch.add(path));
        watcher.on("error", (error) => logger.error({ err: error, folder: path }, "watching a folder failed"));
        return;
      } catch (error) {
        if (!isMissing(error)) throw new Error(`watching ${path} failed`, { cause: error });
      }
      // The folder does not exist yet: watch its parent, made if need be, and attach once it appears.
      await mkdir(dirname(path), { recursive: true });
      watcher = watch(dirname(path), (_event, changed) => {
        if (changed === null || changed.toString() !== basename(path)) return;
        batch.add(path);
        attach().catch((error: unknown) => logger.error({ err: error, folder: path }, "watching a folder failed"));
      });
      watcher.on("error", (error) => logger.error({ err: error, folder: dirname(path) }, "watching a folder failed"));
    };
    await attach();
    return async () => {
      closed = true;
      batch.cancel();
      watcher?.close();
    };
  },

  async watchProject(projectPath, onChange: ChangeListener): Promise<Unwatch> {
    const root = join(projectPath, NIGHTSHIFT_FOLDER);
    const watchers = new Map<string, FSWatcher>();
    const batch = batcher(onChange);
    let closed = false;
    let refreshing: Promise<void> = Promise.resolve();

    const refresh = (): void => {
      refreshing = refreshing.then(async () => {
        if (closed) return;
        const wanted = new Set(await expandRecordFolders(root, RECORD_FOLDERS));
        for (const [folder, watcher] of watchers) {
          if (wanted.has(folder)) continue;
          watcher.close();
          watchers.delete(folder);
        }
        for (const folder of wanted) {
          if (watchers.has(folder)) continue;
          try {
            const watcher = watch(folder, (_event, changed) => {
              const path = changed === null ? folder : join(folder, changed.toString());
              batch.add(relative(projectPath, path).split(sep).join("/"));
              refresh();
            });
            watcher.on("error", (error) => {
              logger.error({ err: error, folder }, "watching a record folder failed");
              watcher.close();
              watchers.delete(folder);
            });
            watchers.set(folder, watcher);
          } catch (error) {
            if (!isMissing(error)) logger.error({ err: error, folder }, "watching a record folder failed");
          }
        }
      }).catch((error: unknown) => logger.error({ err: error, project: projectPath }, "working out the record folders failed"));
    };

    refresh();
    await refreshing;
    return async () => {
      closed = true;
      batch.cancel();
      await refreshing;
      for (const watcher of watchers.values()) watcher.close();
      watchers.clear();
    };
  },
});
