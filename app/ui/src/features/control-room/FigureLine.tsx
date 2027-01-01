import { isoOf } from "@core/time";
import { Text, useDirection } from "@mantine/core";
import { axisOf, CHART_SIDE, closestTo, drawnOn, heightOf, highestOf, placeOf, strokesOf } from "@shared/computer-use/time-line";
import { useFormat } from "@shared/format";
import { type PointerEvent, useState } from "react";
import classes from "./figure-line.module.css";

interface Props<T> {
  readonly moments: readonly T[];
  /** The figure the line draws. */
  readonly valueOf: (moment: T) => number | null;
  /** A second figure drawn under it as an area: the part of the first that agents use. */
  readonly partOf?: (moment: T) => number | null;
  /** Two moments further apart than this are not joined: nothing was read between them. */
  readonly joinedWithin: number;
  /** What the line is of, for a screen reader. */
  readonly label: string;
  readonly say: (value: number) => string;
  /** What is said under the line while no moment of it is pointed at, from the highest figure. */
  readonly highest: (amount: string, when: string) => string;
  readonly testId: string;
}

const PERCENT = 100;

/** How a figure went over time, in a small line. Pointing at it, or moving along it with the arrow keys, tells the figure of that moment. */
export const FigureLine = <T extends { readonly at: number }>({ moments, valueOf, partOf, joinedWithin, label, say, highest, testId }: Props<T>) => {
  const format = useFormat();
  const { dir } = useDirection();
  const [chosenAt, setChosenAt] = useState<number | null>(null);
  const axis = axisOf(moments);
  const top = highestOf(moments, valueOf);
  if (axis === null || top === null || axis.from === axis.to) return null;
  const isBroken = (from: number, to: number): boolean => to - from > joinedWithin;
  const { line } = drawnOn(axis, top.value, strokesOf(moments, valueOf, isBroken));
  const area = partOf === undefined ? "" : drawnOn(axis, top.value, strokesOf(moments, partOf, isBroken)).area;
  const read = moments.filter((moment) => valueOf(moment) !== null);
  const chosen = chosenAt === null ? null : closestTo(read, chosenAt);
  const value = chosen === null ? null : valueOf(chosen);
  const time = (at: number): string => format.time(isoOf(at));
  const words = chosen === null || value === null ? highest(say(top.value), time(top.at)) : `${time(chosen.at)} · ${say(value)}`;
  const point = (event: PointerEvent<HTMLDivElement>) => {
    const { left, width } = event.currentTarget.getBoundingClientRect();
    const share = (event.clientX - left) / width;
    setChosenAt(axis.from + (dir === "rtl" ? 1 - share : share) * (axis.to - axis.from));
  };
  const last = read.length - 1;
  return (
    <div className={classes.line} data-testid={testId}>
      <input
        type="range"
        className={classes.moment}
        min={0}
        max={last}
        value={chosen === null ? last : read.indexOf(chosen)}
        aria-label={label}
        aria-valuetext={words}
        onChange={(event) => { setChosenAt(read[Number(event.currentTarget.value)]?.at ?? null); }}
        onBlur={() => { setChosenAt(null); }}
      />
      <div className={classes.plot} onPointerDown={point} onPointerMove={point} onPointerLeave={() => { setChosenAt(null); }}>
        <svg className={classes.drawing} viewBox={`0 0 ${String(CHART_SIDE)} ${String(CHART_SIDE)}`} preserveAspectRatio="none" aria-hidden>
          <path className={classes.part} d={area} />
          <path className={classes.stroke} d={line} vectorEffect="non-scaling-stroke" />
        </svg>
        {chosen !== null && value !== null && (
          <span className={classes.dot} style={{ insetInlineStart: `${String(placeOf(axis, chosen.at) * PERCENT)}%`, insetBlockStart: `${String((1 - heightOf(value, top.value)) * PERCENT)}%` }} />
        )}
      </div>
      <Text size="xs" c="dimmed" className={classes.words}>
        {words}
      </Text>
    </div>
  );
};
