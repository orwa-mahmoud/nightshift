import { dirname, join, relative, sep } from "node:path";
import { watch } from "chokidar";
import type { ChangeListener, ChangeWatcher, Logger, Unwatch } from "../application/ports.js";
import { CHANGE_BATCH_MS, NIGHTSHIFT_FOLDER, WATCH_IGNORED_FOLDERS } from "./config.js";

const EVENTS = ["add", "change", "unlink", "addDir", "unlinkDir"] as const;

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

export const chokidarWatcher = (logger: Logger): ChangeWatcher => ({
  async watchFile(path, onChange): Promise<Unwatch> {
    // The parent folder is watched so a list that does not exist yet is seen when it is created.
    const folder = dirname(path);
    const watcher = watch(folder, { ignoreInitial: true, depth: 0 });
    const batch = batcher(() => onChange());
    for (const event of EVENTS) {
      watcher.on(event, (changed: string) => {
        if (changed === path) batch.add(changed);
      });
    }
    watcher.on("error", (error: unknown) => logger.error({ err: error, path }, "watching the project list failed"));
    return async () => {
      batch.cancel();
      await watcher.close();
    };
  },

  async watchProject(projectPath, onChange: ChangeListener): Promise<Unwatch> {
    const root = join(projectPath, NIGHTSHIFT_FOLDER);
    const ignored = WATCH_IGNORED_FOLDERS.map((folder) => join(root, folder));
    const watcher = watch(root, {
      ignoreInitial: true,
      ignored: (path: string) => ignored.some((folder) => path === folder || path.startsWith(folder + sep)),
    });
    const batch = batcher(onChange);
    for (const event of EVENTS) {
      watcher.on(event, (changed: string) => batch.add(relative(projectPath, changed).split(sep).join("/")));
    }
    watcher.on("error", (error: unknown) => logger.error({ err: error, project: projectPath }, "watching project records failed"));
    return async () => {
      batch.cancel();
      await watcher.close();
    };
  },
});
