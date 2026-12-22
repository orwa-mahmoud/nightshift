import type { LeaveReason } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { Box, ScrollArea, Stack, Text, UnstyledButton } from "@mantine/core";
import { useFormat } from "@shared/format";
import { type Icon, IconAlertTriangle, IconArrowBackUp, IconCheck, IconEye, IconGitMerge, IconHourglass, IconPencil, IconPlayerPause, IconPlayerPlay, IconRubberStamp, IconThumbUp, IconTrophy, IconUserMinus, IconX } from "@tabler/icons-react";
import { memo, type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { byDay, MOMENT_MARKS } from "../moments";
import classes from "./floor.module.css";
import { useWorkerName } from "./FloorGlance";
import { countBy } from "./scene/timing";
import type { StepWord, StoryLine } from "./story";

interface Mark {
  readonly colour: string;
  readonly icon: Icon;
}
const STEP_MARKS: Readonly<Record<StepWord, Mark>> = {
  findings: { colour: "red", icon: IconPencil },
  seriousFindings: { colour: "red", icon: IconAlertTriangle },
  changesRequested: { colour: "orange", icon: IconArrowBackUp },
  approved: { colour: "teal", icon: IconRubberStamp },
  integrated: { colour: "teal", icon: IconGitMerge },
  checkFailed: { colour: "red", icon: IconX },
  mergeFailed: { colour: "red", icon: IconX },
  presented: { colour: "violet", icon: IconEye },
  revised: { colour: "violet", icon: IconPencil },
  withdrawn: { colour: "gray", icon: IconUserMinus },
  withoutJudge: { colour: "gray", icon: IconUserMinus },
  ballot: { colour: "violet", icon: IconCheck },
  recommended: { colour: "violet", icon: IconThumbUp },
  verdict: { colour: "yellow", icon: IconTrophy },
};
/** An agent that left its item before it was done, by why it left. */
const LEFT_MARKS: Readonly<Record<LeaveReason, Mark>> = {
  crashed: { colour: "red", icon: IconAlertTriangle },
  stuck: { colour: "orange", icon: IconAlertTriangle },
  "out-of-usage": { colour: "yellow", icon: IconHourglass },
  "signed-out": { colour: "orange", icon: IconUserMinus },
  "taken-off": { colour: "gray", icon: IconUserMinus },
};
/** One that failed and gave no reason. */
const FAILED_MARK: Mark = { colour: "red", icon: IconX };
const PAUSE_MARKS: Readonly<Record<"paused" | "resumed", Mark>> = { paused: { colour: "gray", icon: IconPlayerPause }, resumed: { colour: "blue", icon: IconPlayerPlay } };

export const markOf = (line: StoryLine): Mark => {
  if (line.kind === "moment") {
    const { kind, left, failed } = line.event;
    if (left !== null) return LEFT_MARKS[left];
    return failed ? FAILED_MARK : MOMENT_MARKS[kind];
  }
  return line.kind === "step" ? STEP_MARKS[line.word] : PAUSE_MARKS[line.kind];
};

/** The item a line is about; null for one about the whole shift. */
export const itemOf = (line: StoryLine): string | null => {
  if (line.kind === "moment") return line.event.itemId;
  return line.kind === "step" ? line.itemId : null;
};

/** A line in words: what happened, who did it, and at which item. */
export const useLineWords = () => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const workerName = useWorkerName();
  return (line: StoryLine, itemNumber: number | null): string => {
    const item = itemNumber === null ? [] : [t("floor.item", { number: itemNumber })];
    if (line.kind === "paused") return [t("floor.steps.paused"), t(`pause.why.${line.pause.why}`)].join(" · ");
    if (line.kind === "resumed") return t("floor.steps.resumed");
    if (line.kind === "step") return [t(`floor.steps.${line.word}`), ...(line.who?.role == null ? [] : [workerName({ role: line.who.role, number: line.who.number })]), ...item].join(" · ");
    const { kind, role, number, failed, left } = line.event;
    return [left === null ? t(`floor.kinds.${kind}`) : t(`floor.left.${left}`), ...(role === null ? [] : [workerName({ role, number })]), ...item, ...(failed && left === null ? [t("floor.failedExit")] : [])].join(" · ");
  };
};

interface RowProps {
  readonly line: StoryLine;
  readonly itemNumber: number | null;
  readonly now: boolean;
  readonly ahead: boolean;
  readonly onSeek: (time: number) => void;
}

/** One line. Only those that change are drawn again as the shift plays: a long one has thousands. */
const Row = memo(function Row({ line, itemNumber, now, ahead, onSeek }: RowProps) {
  const format = useFormat();
  const words = useLineWords();
  const { colour, icon: MarkIcon } = markOf(line);
  return (
    <UnstyledButton className={classes.moment} data-testid="floor-moment" data-now={now} data-ahead={ahead} aria-current={now ? "step" : undefined} onClick={() => { onSeek(Date.parse(line.at)); }}>
      <Box component="span" className={classes.mark} c={`var(--mantine-color-${colour}-6)`} bg={`var(--mantine-color-${colour}-light)`} aria-hidden>
        <MarkIcon size={13} stroke={2} />
      </Box>
      <Text span size="xs" fw={600} truncate>
        {words(line, itemNumber)}
      </Text>
      <Text span size="xs" c="dimmed" className={classes.time}>
        {format.time(line.at)}
      </Text>
    </UnstyledButton>
  );
});

/** How many lines are drawn together, and how tall one is, as its style has it. */
const CHUNK = 60;
const LINE = 30;
/** A list of up to this many lines is drawn whole. */
const WHOLE = 300;
/** How far outside the view a chunk is drawn already, so the keyboard and a quick scroll find its lines there. */
const AHEAD = "900px 0px";

/** Some lines that follow each other. Away from the view only their room is kept: a shift of days has thousands of them. */
const Chunk = ({ view, lines, kept, children }: Readonly<{ view: HTMLElement | null; lines: number; kept: boolean; children: () => ReactNode }>) => {
  const box = useRef<HTMLDivElement>(null);
  const [near, setNear] = useState(typeof IntersectionObserver === "undefined");
  useEffect(() => {
    const element = box.current;
    if (element === null || view === null || typeof IntersectionObserver === "undefined") return undefined;
    const observer = new IntersectionObserver((entries) => { setNear(entries.at(-1)?.isIntersecting === true); }, { root: view, rootMargin: AHEAD });
    observer.observe(element);
    return () => { observer.disconnect(); };
  }, [view]);
  return (
    <div ref={box} style={{ minBlockSize: lines * LINE }}>
      {(near || kept) && children()}
    </div>
  );
};

const chunked = <T,>(lines: readonly T[]): readonly (readonly T[])[] => Array.from({ length: Math.ceil(lines.length / CHUNK) }, (_, index) => lines.slice(index * CHUNK, (index + 1) * CHUNK));

/** The rows of one chunk of the story, as they stand at `at`. */
const chunkRows = (lines: readonly StoryLine[], reached: string | null, at: number, numberOf: (itemId: string) => number, onSeek: (time: number) => void) =>
  lines.map((line) => {
    const itemId = itemOf(line);
    return <Row key={line.id} line={line} itemNumber={itemId === null ? null : numberOf(itemId)} now={line.id === reached} ahead={Date.parse(line.at) > at} onSeek={onSeek} />;
  });

/** Scrolls the list just far enough to show the line reached, and nothing around the list: the scene stays where the person has it. */
const showReached = (view: HTMLElement): void => {
  const line = view.querySelector("[aria-current]")?.getBoundingClientRect();
  if (line === undefined) return;
  const around = view.getBoundingClientRect();
  if (line.top < around.top) view.scrollTop -= around.top - line.top;
  else if (line.bottom > around.bottom) view.scrollTop += line.bottom - around.bottom;
};

interface Props {
  readonly story: readonly StoryLine[];
  /** The moment the floor shows, as a time. */
  readonly at: number;
  readonly numberOf: (itemId: string) => number;
  readonly onSeek: (time: number) => void;
}

/** What happened in the shift under its days: a press shows the floor as it stood then, and the line reached is kept in view. */
export const FloorMoments = ({ story, at, numberOf, onSeek }: Readonly<Props>) => {
  const format = useFormat();
  const [view, setView] = useState<HTMLDivElement | null>(null);
  const days = useMemo(() => byDay(story).map(({ day, events }) => ({ day, first: events[0]?.at ?? day, chunks: chunked(events) })), [story]);
  const times = useMemo(() => story.map((line) => Date.parse(line.at)), [story]);
  const reached = story[countBy(times, at) - 1]?.id ?? null;
  useEffect(() => { if (view !== null) showReached(view); }, [view, reached]);
  // The lists above this one grow and shrink with what they say, and the line reached stays in view meanwhile.
  useEffect(() => {
    if (view === null) return undefined;
    const observer = new ResizeObserver(() => { showReached(view); });
    observer.observe(view);
    return () => { observer.disconnect(); };
  }, [view]);
  return (
    <ScrollArea viewportRef={setView} style={{ flex: 1 }}>
      <Stack gap="sm">
        {days.map(({ day, first, chunks }) => (
          <Stack key={day} gap={0}>
            <Text size="xs" c="dimmed" fw={600} pb={4}>
              {format.day(first)}
            </Text>
            {chunks.map((lines) => (
              <Chunk key={lines[0]?.id} view={view} lines={lines.length} kept={story.length <= WHOLE || lines.some(({ id }) => id === reached)}>
                {() => chunkRows(lines, reached, at, numberOf, onSeek)}
              </Chunk>
            ))}
          </Stack>
        ))}
      </Stack>
    </ScrollArea>
  );
};
