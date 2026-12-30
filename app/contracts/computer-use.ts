/** What one shift uses of the computer, live or archived. The UI and the server read the path from here only. */
export const COMPUTER_USE_PATH = "/api/projects/:projectId/shifts/:shiftId/computer-use" as const;

/** What a shift's own processes and folders take. A figure that could not be read is null, never 0. */
export interface ComputerFigures {
  /** The memory the shift's processes hold, in bytes. */
  readonly memory: number | null;
  /** Processor cores in use: 1.5 is one and a half cores. */
  readonly processor: number | null;
  /** The shift's folder and its worktrees, in bytes. */
  readonly disk: number | null;
  /** The agents at work, those that run inside a session of their host too. */
  readonly agents: number | null;
}

/** The figures at one time. */
export interface ComputerSample extends ComputerFigures {
  /** Epoch milliseconds. */
  readonly at: number;
  /** At least one of the agents ran inside a session, so its memory cannot be told from the session's. */
  readonly insideSession: boolean;
}

/** What a reader of a shift's highest figures has to know, since the figures do not say it. */
export interface FigureLimits {
  /** Memory that programs share was counted in each of them, so the shift took less than its figure. */
  readonly memoryAtMost: boolean;
  /** The memory could not be read for a part of the work, so a higher moment may be missing. */
  readonly memoryInPart: boolean;
  /** The shift worked in the project's own folder, so its disk is that of its records alone. */
  readonly recordsOnly: boolean;
}

/** The answer of `COMPUTER_USE_PATH`. */
export interface ComputerUse {
  /** Whether this shift records it: the setting in force for a live shift; for an ended one, whether it did. */
  readonly recording: boolean;
  /** The newest sample, only while the shift is at work; null otherwise. */
  readonly now: ComputerSample | null;
  /** The highest figure of each kind over the whole shift; null when nothing was recorded. */
  readonly highest: ComputerFigures | null;
  readonly limits: FigureLimits;
  /** Every sample kept, oldest first; empty when nothing was recorded. */
  readonly samples: readonly ComputerSample[];
  /** The computer's own memory in bytes and its cores, to read the figures against; null when unknown. */
  readonly computer: { readonly memory: number | null; readonly cores: number | null };
}

/** What all of a project's shifts use of the computer together, and each of them. */
export const PROJECT_COMPUTER_USE_PATH = "/api/projects/:projectId/computer-use" as const;

/** One shift of the project: one that has figures, or one at work that has none yet. */
export interface ShiftComputerUse {
  readonly shiftId: string;
  readonly title: string;
  /** The newest sample, while it is at work and the sample still tells what it uses; null otherwise. */
  readonly now: ComputerSample | null;
  readonly highest: ComputerFigures | null;
  readonly limits: FigureLimits;
  /** When its first sample was taken, epoch milliseconds; null when nothing was recorded. */
  readonly firstAt: number | null;
  /** When its last sample was taken, epoch milliseconds; null when nothing was recorded. */
  readonly lastAt: number | null;
}

/** What several running shifts use together. */
export interface RunningFigures extends Omit<ComputerFigures, "disk"> {
  /** One of them counts memory that programs share in each of them, so they take less than this. */
  readonly memoryAtMost?: boolean;
}

/** The answer of `PROJECT_COMPUTER_USE_PATH`. */
export interface ProjectComputerUse {
  /** The project's setting. */
  readonly recording: boolean;
  /**
   * Its running shifts added together: memory, processor and agents; null when none is running, or none of them
   * has a figure of the last minutes. A figure one of them could not read is null, never a sum that leaves it out.
   */
  readonly now: RunningFigures | null;
  /**
   * The project's records folder with every worktree of its shifts and agents, in bytes, and when it was measured;
   * null until it was measured or when it cannot be read.
   */
  readonly disk: { readonly bytes: number; readonly at: number } | null;
  /** Newest first, live and archived. */
  readonly shifts: readonly ShiftComputerUse[];
  /** How many more shifts it has, live and archived, with nothing recorded. */
  readonly unrecorded: number;
  /** When the first sample of any of its shifts was taken, epoch milliseconds; null when none was. */
  readonly since: number | null;
  readonly computer: { readonly memory: number | null; readonly cores: number | null };
}
