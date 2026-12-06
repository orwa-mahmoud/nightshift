import { readdir, stat } from "node:fs/promises";
import { dirname, join } from "node:path";
import { FolderRequestError, type FolderBrowser } from "../application/projects/project-commands.js";
import { NIGHTSHIFT_FOLDER } from "./config.js";

/** The most subfolders the picker lists for one folder; past that the listing says it was cut. */
export const FOLDER_LIST_LIMIT = 500;

const ABSENT = new Set(["ENOENT", "ENOTDIR"]);

const holdsNightshift = async (path: string): Promise<boolean> => {
  try {
    return (await stat(join(path, NIGHTSHIFT_FOLDER))).isDirectory();
  } catch (error) {
    if (error instanceof Error && "code" in error && typeof error.code === "string" && ABSENT.has(error.code)) return false;
    throw error;
  }
};

/** A folder's visible subfolders, sorted by name; hidden folders are left out. */
export const fileSystemFolderBrowser: FolderBrowser = {
  async list(path) {
    let names: string[];
    try {
      names = (await readdir(path, { withFileTypes: true }))
        .filter((entry) => entry.isDirectory() && !entry.name.startsWith("."))
        .map((entry) => entry.name)
        .sort((left, right) => left.localeCompare(right));
    } catch (error) {
      throw new FolderRequestError(`the folder ${path} cannot be read: ${error instanceof Error ? error.message : String(error)}`);
    }
    const shown = names.slice(0, FOLDER_LIST_LIMIT);
    const entries = await Promise.all(shown.map(async (name) => ({ name, path: join(path, name), hasNightshift: await holdsNightshift(join(path, name)) })));
    const parent = dirname(path);
    return { path, parent: parent === path ? null : parent, entries, cut: names.length > shown.length };
  },
};
