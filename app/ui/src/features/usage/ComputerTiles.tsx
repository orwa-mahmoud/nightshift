import type { ProjectComputerUse } from "@contracts/computer-use";
import { NAMESPACES } from "@core/constants";
import { isoOf } from "@core/time";
import { MEASURE_ICONS, useFigureWords } from "@shared/computer-use/figure-words";
import { figureOf, highestShift, type Measure, MEASURES, NO_FIGURE } from "@shared/computer-use/figures";
import { useFormat } from "@shared/format";
import { StatTile, StatTiles } from "@shared/ui/StatTile";
import { useTranslation } from "react-i18next";

interface Tile {
  readonly value: string;
  readonly note: string | undefined;
}

/** The quiet line under a figure, of the parts there are. */
const noted = (...parts: readonly (string | null)[]): string | undefined => parts.filter((part) => part !== null).join(" · ") || undefined;

/**
 * The project as a whole: what its running shifts use together now, against what the computer has, or, while none runs,
 * the most that one of its shifts took; and the disk all of its shifts take.
 */
export const ComputerTiles = ({ use, running }: Readonly<{ use: ProjectComputerUse; running: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.usage);
  const format = useFormat();
  const { name, say, ofComputer, noteOf } = useFigureWords();
  const { now, disk, recording, computer } = use;
  /** Why no figure of the moment is there at all. */
  const missing = (): string => {
    if (!running) return t("computer.idle");
    return t(recording ? "computer.noFigures" : "computer.off");
  };
  /** The highest figure of the shift that took the most, said to be that. */
  const ofHighest = (measure: Measure): Tile => {
    const most = running ? null : highestShift(use.shifts, measure);
    if (most === null) return { value: NO_FIGURE, note: missing() };
    const limit = noteOf(measure, most.limits);
    return { value: say(measure, figureOf(most.highest, measure)), note: noted(t("computer.highestIdle"), limit) };
  };
  const ofNow = (measure: Exclude<Measure, "disk">): Tile => {
    if (now === null) return ofHighest(measure);
    const figure = figureOf(now, measure);
    if (figure === null) return { value: NO_FIGURE, note: say(measure, null) };
    const against = ofComputer(measure, computer);
    const limit = noteOf(measure, { memoryAtMost: now.memoryAtMost ?? false, memoryInPart: false, recordsOnly: false });
    return { value: say(measure, figure), note: noted(against, limit) };
  };
  const ofDisk = (): Tile => {
    if (disk === null) return { value: NO_FIGURE, note: t("computer.noDisk") };
    return { value: say("disk", disk.bytes), note: t("computer.disk", { when: format.dateTime(isoOf(disk.at)) }) };
  };
  return (
    <StatTiles>
      {MEASURES.map((measure) => (
        <StatTile key={measure} icon={MEASURE_ICONS[measure]} label={name(measure)} {...(measure === "disk" ? ofDisk() : ofNow(measure))} data-testid="project-computer" data-measure={measure} />
      ))}
    </StatTiles>
  );
};
