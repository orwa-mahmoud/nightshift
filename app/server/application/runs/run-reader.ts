import type { RunDetail } from "../../../contracts/runs.js";

/** Reads a project's run folders. Writes nothing. */
export interface RunReader {
  readAll(projectPath: string): Promise<readonly RunDetail[]>;
  /** A file inside the run, addressed by its path relative to the run folder. Nothing outside it. */
  readRelative(projectPath: string, runId: string, runRelative: string): Promise<string | undefined>;
}
