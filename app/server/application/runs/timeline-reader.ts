import type { TimelineRecords } from "../../domain/runs/timeline.js";

/** Reads the files a shift's timeline is built from. Writes nothing. */
export interface TimelineReader {
  read(projectPath: string, runId: string): Promise<TimelineRecords | undefined>;
  /** The shift run ids whose timeline a change to these project-relative paths can affect. */
  runsFor(projectPath: string, paths: readonly string[]): Promise<readonly string[]>;
}
