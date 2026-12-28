import type { UsageTotals } from "@contracts/history";
import { NAMESPACES } from "@core/constants";
import { useFormat } from "@shared/format";
import { StatTile, StatTiles } from "@shared/ui/StatTile";
import { IconArrowUpRight, IconBulb, IconClock, IconDatabase, IconPlayerPause, IconSparkles } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { cacheOf } from "./usage-views";

const ICON_SIZE = 14;

/** The time and the tokens of everything a usage view counts, one tile a figure. */
export const UsageTiles = ({ total }: Readonly<{ total: UsageTotals }>) => {
  const { t } = useTranslation(NAMESPACES.usage);
  const format = useFormat();
  const cache = cacheOf(total);
  return (
    <StatTiles>
      <StatTile icon={<IconClock size={ICON_SIZE} />} label={t("tiles.working")} value={format.duration(total.workingSeconds)} note={t("tiles.workingNote")} />
      <StatTile icon={<IconPlayerPause size={ICON_SIZE} />} label={t("tiles.paused")} value={format.duration(total.pausedSeconds)} note={t("tiles.pausedNote")} />
      <StatTile icon={<IconArrowUpRight size={ICON_SIZE} />} label={t("tiles.input")} value={format.compact(total.input)} note={t("tiles.inputNote")} />
      <StatTile
        icon={<IconDatabase size={ICON_SIZE} />}
        label={t("tiles.cache")}
        value={format.compact(cache)}
        note={cache === null ? undefined : t("tiles.cacheNote", { read: format.compact(total.cacheRead), written: format.compact(total.cacheWrite) })}
      />
      <StatTile icon={<IconSparkles size={ICON_SIZE} />} label={t("tiles.output")} value={format.compact(total.output)} note={t("tiles.outputNote")} />
      <StatTile icon={<IconBulb size={ICON_SIZE} />} label={t("tiles.reasoning")} value={format.compact(total.reasoning)} note={t("tiles.reasoningNote")} />
    </StatTiles>
  );
};
