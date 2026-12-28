import type { ComputerFigures, ComputerUse, FigureLimits, ShiftComputerUse } from "@contracts/computer-use";
import { SECOND_MS } from "@core/time";

/** The setting that turns the recording on and off, by its name in the rules file. */
export const RECORDING_SETTING = "shift.recordComputerUse";

/** How often the figures are read again while a shift runs. */
export const COMPUTER_USE_EVERY_MS = 30 * SECOND_MS;

/** What is recorded of the computer, in the order every screen shows it. */
export const MEASURES = ["memory", "processor", "disk", "agents"] as const satisfies readonly (keyof ComputerFigures)[];
export type Measure = (typeof MEASURES)[number];

/** The figures that follow the work of the moment; the disk is measured on its own, more rarely. */
export type WorkingFigures = Omit<ComputerFigures, "disk">;

/** The computer the figures are read against, its memory in bytes and its cores; null for what is not known. */
export type ComputerSize = ComputerUse["computer"];

/** The computer an answer names, with whatever its core leaves out read as unknown. */
export const computerOf = (answer: { readonly computer?: Partial<ComputerSize> }): ComputerSize => ({ memory: answer.computer?.memory ?? null, cores: answer.computer?.cores ?? null });

/** What the figures of an answer leave unsaid; a core that does not tell says nothing against them. */
export const limitsOf = (answer: { readonly limits?: Partial<FigureLimits> }): FigureLimits => ({
  memoryAtMost: answer.limits?.memoryAtMost ?? false,
  memoryInPart: answer.limits?.memoryInPart ?? false,
  recordsOnly: answer.limits?.recordsOnly ?? false,
});

/** Stands where there is no figure to show; what it means is said beside it. */
export const NO_FIGURE = "—";

/** One figure; null when it could not be read. */
export const figureOf = (figures: Partial<ComputerFigures> | null, measure: Measure): number | null => figures?.[measure] ?? null;

/** The shift that took the most of one measure; null when none has a figure of it. */
export const highestShift = (shifts: readonly ShiftComputerUse[], measure: Measure): ShiftComputerUse | null =>
  shifts.reduce<ShiftComputerUse | null>((most, shift) => {
    const figure = figureOf(shift.highest, measure);
    return figure === null || figure <= (figureOf(most?.highest ?? null, measure) ?? -1) ? most : shift;
  }, null);
