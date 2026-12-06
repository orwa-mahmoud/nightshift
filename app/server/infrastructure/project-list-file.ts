import { readFile } from "node:fs/promises";
import type { ProjectListSource } from "../application/ports.js";

const isMissing = (error: unknown): boolean =>
  error instanceof Error && "code" in error && (error.code === "ENOENT" || error.code === "ENOTDIR");

export const projectListFile = (location: string): ProjectListSource => ({
  location,
  async read() {
    try {
      return await readFile(location, "utf8");
    } catch (error) {
      if (isMissing(error)) return undefined;
      throw new Error(`reading the project list at ${location} failed`, { cause: error });
    }
  },
});
