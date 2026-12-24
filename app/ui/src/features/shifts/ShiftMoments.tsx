import type { ShiftDetail } from "@contracts/shifts";
import type { TimelineEvent } from "@contracts/timeline";
import { parseInline, plainText } from "@shared/markdown/parse";
import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { Badge, Box, Group, Paper, Stack, Text, UnstyledButton } from "@mantine/core";
import type { OpensDecision } from "@shared/decisions/DecisionCard";
import { useFormat } from "@shared/format";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import { useTranslation } from "react-i18next";
import { useWorkerName } from "./floor/FloorGlance";
import { byDay, markOfMoment } from "./moments";
import type { ShiftDecisions } from "./shift-decisions";
import moments from "./moments.module.css";
import classes from "./shift.module.css";
import { InlineText } from "@shared/markdown/InlineText";

/** The shift's moments in order, as the floor replays them: under each day, a time, a marked kind and what it was about. A decision's moment opens the decision. */
export const ShiftMoments = ({ shift, events, decisions, empty, onOpenDecision }: Readonly<{ shift: ShiftDetail; events: readonly TimelineEvent[]; decisions: ShiftDecisions; empty: string; onOpenDecision: OpensDecision }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const workerName = useWorkerName();
  if (events.length === 0) return <StateView state={{ kind: "empty", message: empty }} />;
  const numberOf = (itemId: string | null) => shift.items.find((item) => item.id === itemId)?.number;
  return (
    <Paper className={classNames(classes.panel, surfaces.solid)}>
      <Stack gap="lg">
        {byDay(events).map(({ day, events: ofDay }) => (
          <section key={day} className={moments.day}>
            <Text component="h3" className={moments.dayHeading}>
              {ofDay[0] === undefined ? day : format.day(ofDay[0].at)}
            </Text>
            <ol className={moments.list}>
              {ofDay.map((event) => {
                const number = numberOf(event.itemId);
                const mark = markOfMoment(event);
                const MarkIcon = mark.icon;
                const about = [event.left === null ? null : t(`floor.left.${event.left}`), event.said, event.title].filter((part) => part !== null).join(" · ");
                const decision = decisions.decisions.find((candidate) => candidate.id === event.decisionId);
                const words = about === "" ? (decision?.title ?? "") : about;
                return (
                  <Box component="li" key={event.id} className={moments.moment} __vars={{ "--mark": `var(--mantine-color-${mark.colour}-6)`, "--mark-words": `var(--mantine-color-${mark.colour}-text)`, "--mark-soft": `var(--mantine-color-${mark.colour}-light)` }} data-kind={event.kind}>
                    <Text size="xs" c="dimmed" className={moments.time}>
                      {format.time(event.at)}
                    </Text>
                    <span className={moments.marker} aria-hidden>
                      <MarkIcon size={14} stroke={2} />
                    </span>
                    <div className={moments.body}>
                      <Group gap={8} wrap="nowrap">
                        <Text size="sm" fw={600} className={moments.kind}>
                          {t(`floor.kinds.${event.kind}`)}
                        </Text>
                        {event.role !== null && (
                          <Text size="sm" style={{ flex: "none" }} data-testid="moment-agent">
                            {workerName({ role: event.role, number: event.number })}
                          </Text>
                        )}
                        {number !== undefined && (
                          <Badge size="xs" variant="light" color="gray" style={{ flex: "none" }}>
                            {t("floor.item", { number })}
                          </Badge>
                        )}
                      </Group>
                      {words !== "" && decision === undefined && (
                        <Text size="sm" c="dimmed" lineClamp={2} dir="auto" title={plainText(parseInline(words))} className={classNames(surfaces.ownWords, moments.about)}>
                          <InlineText text={words} />
                        </Text>
                      )}
                      {decision !== undefined && (
                        <UnstyledButton className={moments.opens} title={plainText(parseInline(words))} onClick={() => { onOpenDecision(decision); }}>
                          <Text component="span" size="sm" lineClamp={2} dir="auto" className={classNames(surfaces.ownWords, moments.about)}>
                            <InlineText text={words} />
                          </Text>
                        </UnstyledButton>
                      )}
                      {decisions.missing.some(({ id }) => id === event.decisionId) && (
                        <Text size="xs" c="dimmed" data-testid="moment-missing">{t("decisionMissing")}</Text>
                      )}
                    </div>
                  </Box>
                );
              })}
            </ol>
          </section>
        ))}
      </Stack>
    </Paper>
  );
};
