import type { TimelineHelper } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { isoOfEpoch } from "@core/time";
import { Badge, Group, Stack, Text } from "@mantine/core";
import { useHostName } from "@shared/agents/use-host-name";
import { useFormat } from "@shared/format";
import { InlineText } from "@shared/markdown/InlineText";
import { plainWords } from "@shared/markdown/parse";
import { modelColourOf, modelNameOf } from "@shared/models/models";
import surfaces from "@shared/ui/surfaces.module.css";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import classes from "./shift.module.css";

/** An agent noticed at work by its program, its model and, for a subagent, its own name, as far as each is known. */
export const useHelperName = (): ((helper: Pick<TimelineHelper, "host" | "model" | "name">) => string) => {
  const hostName = useHostName();
  return useCallback(({ host, model, name }) => [name, model === null ? null : modelNameOf(model), hostName(host)].filter((part) => part !== null && part !== "").join(" · "), [hostName]);
};

/** When it worked, for how long, how it ended and what it used; a figure nobody told is said to be unknown. */
const useHelperFigures = () => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  return ({ from, to, ended, tokens }: TimelineHelper, dated: boolean): string => {
    const used = tokens === null ? null : t("receiptCard.usage", { tokens: format.compact(tokens) });
    const parts = to === null || ended === null
      ? [t("helper.since", { time: format.time(isoOfEpoch(from)) }), used]
      : [dated ? format.dateTime(isoOfEpoch(from)) : null, format.duration(to - from), t(`helper.ends.${ended}`), used ?? t("helper.tokensUnknown")];
    return parts.filter((part) => part !== null).join(" · ");
  };
};

/** One agent noticed at work: who it is, its item where that is known, what it was asked, and its figures. */
export const HelperLine = ({ helper, itemNumber, onItem = false }: Readonly<{ helper: TimelineHelper; itemNumber: number | undefined; /** It stands on its item's own page, which names no item and says when it began; a timeline says that beside the row. */ onItem?: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const nameOf = useHelperName();
  const format = useFormat();
  const figuresOf = useHelperFigures();
  return (
    <Stack gap={2} miw={0} data-testid="helper" data-working={helper.to === null}>
      <Group gap={8} wrap="wrap" style={{ rowGap: 2 }}>
        <span className={classes.chipDot} style={{ background: modelColourOf(helper.model ?? helper.host) }} />
        <Text size="sm" fw={500}>{nameOf(helper)}{(helper.agents ?? 1) > 1 && ` ×${format.number(helper.agents ?? 1)}`}</Text>
        {!onItem && <Badge size="xs" variant="light" color="gray" tt="none" style={{ flex: "none" }}>{itemNumber === undefined ? t("helper.itemUnknown") : t("floor.item", { number: itemNumber })}</Badge>}
      </Group>
      {helper.task !== null && (
        <Text size="sm" lineClamp={2} dir="auto" title={plainWords(helper.task)} className={surfaces.ownWords}>
          <InlineText text={helper.task} />
        </Text>
      )}
      <Text size="xs" c="dimmed">{figuresOf(helper, onItem)}</Text>
    </Stack>
  );
};
