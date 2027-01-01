import { Group, Paper, Text } from "@mantine/core";
import { classNames } from "@core/class-names";
import surfaces from "@shared/ui/surfaces.module.css";
import type { ReactNode } from "react";
import classes from "./dial.module.css";
import { paintOf, Swatch, type Tone } from "./tones";

/** One part of a dial: its share of the whole, and the words its figure is read by. */
export interface DialPart {
  readonly key: string;
  readonly label: string;
  /** Null for what is left of the whole, which no arc is drawn for. */
  readonly tone: Tone | null;
  /** Null when it could not be read. */
  readonly value: number | null;
  readonly words: string;
}

const RADIUS = 84;
const WIDTH = 200;
const HEIGHT = 104;
const STROKE = 18;
const ARC = `M${String(WIDTH / 2 - RADIUS)} ${String(HEIGHT - 4)}A${String(RADIUS)} ${String(RADIUS)} 0 0 1 ${String(WIDTH / 2 + RADIUS)} ${String(HEIGHT - 4)}`;
/** The arc's length as the parts are measured on it. */
const LENGTH = 100;
/** The gap between two parts. */
const GAP = 0.8;

/** The parts one after another on the arc, as far as the whole reaches. */
const arcsOf = (parts: readonly DialPart[], whole: number) => {
  let from = 0;
  return parts.flatMap(({ key, tone, value }) => {
    const length = whole <= 0 ? 0 : Math.min(((value ?? 0) / whole) * LENGTH, LENGTH - from);
    if (length <= 0 || tone === null) return [];
    const arc = { key, tone, from, length: Math.max(length - GAP, GAP / 2) };
    from += length;
    return [arc];
  });
};

interface Props {
  readonly measure: string;
  readonly icon: ReactNode;
  readonly label: string;
  /** The figure the eye meets first. */
  readonly figure: string;
  /** What the figure is read against, or why there is none. */
  readonly against: string;
  readonly parts: readonly DialPart[];
  /** What the full arc stands for; null when it is not known, and then no arc is filled. */
  readonly whole: number | null;
  readonly children?: ReactNode;
}

/** One dial: an arc filled by its parts, the figure in it, and each part by name and figure under it. */
export const Dial = ({ measure, icon, label, figure, against, parts, whole, children }: Props) => (
  <Paper component="section" className={classNames(classes.dial, surfaces.glass)} data-testid="dial" data-measure={measure} aria-label={label}>
    <Group gap={6} c="dimmed" wrap="nowrap">
      {icon}
      <Text component="h2" size="xs" tt="uppercase" fw={500} className={classes.name}>
        {label}
      </Text>
    </Group>
    <div className={classes.face}>
      <svg viewBox={`0 0 ${String(WIDTH)} ${String(HEIGHT)}`} className={classes.arc} aria-hidden>
        <path d={ARC} className={classes.track} strokeWidth={STROKE} />
        {whole !== null &&
          arcsOf(parts, whole).map(({ key, tone, from, length }) => (
            <path key={key} d={ARC} className={classes.part} stroke={paintOf(tone)} strokeWidth={STROKE} pathLength={LENGTH} strokeDasharray={`${String(length)} ${String(2 * LENGTH)}`} strokeDashoffset={-from} />
          ))}
      </svg>
      <div className={classes.figure}>
        <Text component="p" className={classes.value}>
          {figure}
        </Text>
        <Text component="p" size="xs" c="dimmed">
          {against}
        </Text>
      </div>
    </div>
    <dl className={classes.parts}>
      {parts.map(({ key, label: name, tone, words }) => (
        <div key={key} className={classes.row}>
          <dt>
            <Swatch tone={tone} />
            <Text span size="xs">
              {name}
            </Text>
          </dt>
          <Text component="dd" size="xs" fw={600}>
            {words}
          </Text>
        </div>
      ))}
    </dl>
    {children}
  </Paper>
);
