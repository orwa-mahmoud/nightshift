import type { ProjectComputerUse } from "@contracts/computer-use";
import { NAMESPACES } from "@core/constants";
import { MEASURE_ICONS, useFigureWords } from "@shared/computer-use/figure-words";
import { figureOf, type Measure, MEASURES, NO_FIGURE } from "@shared/computer-use/figures";
import { useFormat } from "@shared/format";
import { StatTile, StatTiles } from "@shared/ui/StatTile";
import { useTranslation } from "react-i18next";

interface Tile {
  readonly value: string;
  readonly note: string | undefined;
}

/** The project as a whole: what its running shifts use together now, against what the computer has, and the disk all of its shifts take. */
export const ComputerTiles = ({ use, running }: Readonly<{ use: ProjectComputerUse; running: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const format = useFormat();
  const { name, say, ofComputer } = useFigureWords();
  const { now, disk, recording, computer } = use;
  /** Why no figure of the moment is there at all. */
  const missing = (): string => {
    if (!running) return t("computer.idle");
    return t(recording ? "computer.noFigures" : "computer.off");
  };
  const ofNow = (measure: Exclude<Measure, "disk">): Tile => {
    if (now === null) return { value: NO_FIGURE, note: missing() };
    const figure = figureOf(now, measure);
    if (figure === null) return { value: NO_FIGURE, note: say(measure, null) };
    return { value: say(measure, figure), note: ofComputer(measure, computer) ?? undefined };
  };
  const ofDisk = (): Tile => {
    if (disk === null) return { value: NO_FIGURE, note: t("computer.noDisk") };
    return { value: say("disk", disk.bytes), note: t("computer.disk", { when: format.dateTime(new Date(disk.at).toISOString()) }) };
  };
  return (
    <StatTiles>
      {MEASURES.map((measure) => (
        <StatTile key={measure} icon={MEASURE_ICONS[measure]} label={name(measure)} {...(measure === "disk" ? ofDisk() : ofNow(measure))} data-testid="project-computer" data-measure={measure} />
      ))}
    </StatTiles>
  );
};
