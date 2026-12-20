import { Stack, Text } from "@mantine/core";
import type { Cast } from "./cast";
import { useDepartureWords } from "./departures";
import classes from "./floor.module.css";
import { STATION_STATES } from "./replay";
import type { Stage } from "./stage";

/** The latest change of hands on each item still going, in words: who left, why, and who came on. */
export const FloorDepartures = ({ stage, cast }: Readonly<{ stage: Stage; cast: Cast }>) => {
  const words = useDepartureWords();
  const open = new Map(stage.papers.filter((paper) => paper.state !== STATION_STATES.done).map((paper) => [paper.itemId, paper.number]));
  const latest = [...new Map(stage.departures.filter((departure) => open.has(departure.itemId)).map((departure) => [departure.itemId, departure])).values()];
  if (latest.length === 0) return null;
  return (
    <Stack gap={6} className={classes.departures} data-testid="floor-departures" aria-live="polite">
      {latest.map((departure) => (
        <Text key={`${departure.id}-${departure.takenBy ?? ""}`} size="sm" fw={500} className={classes.departure}>
          {words(departure, cast, open.get(departure.itemId) ?? 0)}
        </Text>
      ))}
    </Stack>
  );
};
