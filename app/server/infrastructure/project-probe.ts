import { stat } from "node:fs/promises";
import { join } from "node:path";
import { PROJECT_STATES } from "../../contracts/projects.js";
import type { ProjectProbe } from "../application/ports.js";
import { NIGHTSHIFT_FOLDER } from "./config.js";

const isDirectory = async (path: string): Promise<boolean> => {
  try {
    return (await stat(path)).isDirectory();
  } catch (error) {
    if (error instanceof Error && "code" in error && (error.code === "ENOENT" || error.code === "ENOTDIR")) return false;
    throw new Error(`checking ${path} failed`, { cause: error });
  }
};

export const fileSystemProjectProbe: ProjectProbe = {
  async stateOf(path) {
    if (!(await isDirectory(path))) return PROJECT_STATES.missing;
    return (await isDirectory(join(path, NIGHTSHIFT_FOLDER))) ? PROJECT_STATES.ready : PROJECT_STATES.notSetUp;
  },
};
