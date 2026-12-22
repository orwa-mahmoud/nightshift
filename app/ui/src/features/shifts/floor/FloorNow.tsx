import { Box, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import classes from "./floor.module.css";
import { itemOf, markOf, useLineWords } from "./FloorMoments";
import type { StoryLine } from "./story";

interface Props {
  /** The line of the story the floor shows; null before the first. */
  readonly line: StoryLine | null;
  readonly numberOf: (itemId: string) => number;
}

/** What just happened, over the head of the scene: it is read with the scene, without a look at the list. */
export const FloorNow = ({ line, numberOf }: Readonly<Props>) => {
  const format = useFormat();
  const words = useLineWords();
  if (line === null) return null;
  const { colour, icon: MarkIcon } = markOf(line);
  const itemId = itemOf(line);
  return (
    <Box className={classes.now} aria-live="polite" data-testid="floor-now">
      <Box key={line.id} className={classes.caption}>
        <Box component="span" className={classes.mark} c="white" bg={`var(--mantine-color-${colour}-filled)`} aria-hidden>
          <MarkIcon size={13} stroke={2.4} />
        </Box>
        <Text span size="sm" fw={600} truncate>
          {words(line, itemId === null ? null : numberOf(itemId))}
        </Text>
        <Text span size="xs" c="dimmed" className={classes.time}>
          {format.time(line.at)}
        </Text>
      </Box>
    </Box>
  );
};
