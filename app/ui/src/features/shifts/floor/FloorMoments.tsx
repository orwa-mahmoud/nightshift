import type { TimelineEvent } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { Box, Stack, Text, UnstyledButton } from "@mantine/core";
import { useFormat } from "@shared/format";
import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { byDay, MOMENT_MARKS } from "../moments";
import classes from "./floor.module.css";
import { useWorkerName } from "./FloorGlance";

interface Props {
  readonly events: readonly TimelineEvent[];
  /** The moment the floor shows, as a time, and the latest of the list that has happened by then. */
  readonly at: number;
  readonly lastId: string | null;
  readonly numberOf: (itemId: string) => number;
  readonly onSeek: (time: number) => void;
}

/** The shift's moments under their days: a press shows the floor as it stood then, and the one reached is kept in view. */
export const FloorMoments = ({ events, at, lastId, numberOf, onSeek }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const workerName = useWorkerName();
  const reached = useRef<HTMLButtonElement | null>(null);
  useEffect(() => { reached.current?.scrollIntoView({ block: "nearest" }); }, [lastId]);
  return (
    <Stack gap="sm">
      {byDay(events).map(({ day, events: ofDay }) => (
        <Stack key={day} gap={0}>
          <Text size="xs" c="dimmed" fw={600} pb={4}>
            {ofDay[0] === undefined ? day : format.day(ofDay[0].at)}
          </Text>
          {ofDay.map((event) => {
            const { colour, icon: MarkIcon } = MOMENT_MARKS[event.kind];
            const about = [
              event.role === null ? null : workerName({ role: event.role, number: event.number }),
              event.itemId === null ? null : t("floor.item", { number: numberOf(event.itemId) }),
              event.failed && event.left === null ? t("floor.failedExit") : null,
            ].filter((part) => part !== null);
            return (
              <UnstyledButton
                key={event.id}
                ref={event.id === lastId ? reached : null}
                className={classes.moment}
                data-testid="floor-moment"
                data-now={event.id === lastId}
                data-ahead={Date.parse(event.at) > at}
                onClick={() => { onSeek(Date.parse(event.at)); }}
              >
                <Box component="span" className={classes.mark} c={`var(--mantine-color-${colour}-6)`} bg={`var(--mantine-color-${colour}-light)`} aria-hidden>
                  <MarkIcon size={13} stroke={2} />
                </Box>
                <Text span size="xs" fw={600} truncate>
                  {[event.left === null ? t(`floor.kinds.${event.kind}`) : t(`floor.left.${event.left}`), ...about].join(" · ")}
                </Text>
                <Text span size="xs" c="dimmed" className={classes.time}>
                  {format.time(event.at)}
                </Text>
              </UnstyledButton>
            );
          })}
        </Stack>
      ))}
    </Stack>
  );
};
