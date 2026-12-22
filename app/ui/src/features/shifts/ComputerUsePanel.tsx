import type { ComputerSample, ComputerUse } from "@contracts/computer-use";
import type { ShiftDetail, ShiftPause } from "@contracts/shifts";
import { SHIFT_STATES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { dayKey } from "@core/format";
import { scaledText, TYPE_SCALE } from "@core/theme";
import { MINUTE_MS } from "@core/time";
import { Anchor, Group, Stack, Text, useDirection } from "@mantine/core";
import { useFormat } from "@shared/format";
import { projectSettingPath, shiftSettingPath } from "@shared/project-tabs";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { IconCpu, IconDatabase, IconDeviceSdCard, IconUsers } from "@tabler/icons-react";
import type { UseQueryResult } from "@tanstack/react-query";
import { memo, type PointerEvent, type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";
import { axisOf, CHART_SIDE, closestTo, drawingOf, figureOf, heightOf, type Measure, MEASURES, peakOf, placeOf, RECORDING_SETTING, type TimeAxis } from "./computer-use";
import classes from "./computer-use.module.css";
import { isOver } from "./standing";

const MEASURE_ICONS: Readonly<Record<Measure, ReactNode>> = {
  memory: <IconDeviceSdCard size={16} />,
  processor: <IconCpu size={16} />,
  disk: <IconDatabase size={16} />,
  agents: <IconUsers size={16} />,
};

const NO_PAUSES: readonly ShiftPause[] = [];

/** A sample older than this no longer tells how things stand now, so it is shown with its time. */
const NOW_FOR_MS = 2 * MINUTE_MS;

/** Cores in use to two decimals below one core, where most of a shift's waiting is, and to one above. */
const roundedCores = (cores: number): number => {
  const parts = cores < 1 ? 100 : 10;
  return Math.round(cores * parts) / parts;
};

/** Each figure in the unit a person reads it in, and in words when it could not be read. */
const useFigureWords = () => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const words: Readonly<Record<Measure, (value: number) => string>> = {
    memory: format.memory,
    processor: (value) => {
      const count = roundedCores(value);
      return t("computer.cores", { count, amount: format.number(count) });
    },
    disk: format.bytes,
    agents: format.number,
  };
  return (measure: Measure, value: number | null): string => (value === null ? t("computer.unread") : words[measure](value));
};
type FigureWords = ReturnType<typeof useFigureWords>;

/** The time of a sample, with its day where the shift ran over more than one. */
const useWhen = ({ from, to }: TimeAxis) => {
  const format = useFormat();
  const ofOneDay = dayKey(new Date(from)) === dayKey(new Date(to));
  return (at: number): string => {
    const time = new Date(at).toISOString();
    return ofOneDay ? format.time(time) : format.dateTime(time);
  };
};

interface FigureProps {
  readonly label: string;
  readonly words: string;
  readonly unread: boolean;
  /** The figure the eye should meet first. */
  readonly leads: boolean;
}

/** One figure under what it is: how things stand now or at a chosen time, or the highest. */
const Figure = ({ label, words, unread, leads }: FigureProps) => (
  <div>
    <Text component="dt" size="xs" c="dimmed">
      {label}
    </Text>
    <Text component="dd" fw={leads ? 600 : 500} className={classes.value} {...(unread ? { size: "sm", c: "dimmed" } : { fz: scaledText(leads ? TYPE_SCALE.heading : TYPE_SCALE.reading) })}>
      {words}
    </Text>
  </div>
);

/** The line of one measure over the whole shift. */
const Line = memo(function Line({ samples, measure, pauses }: Readonly<{ samples: readonly ComputerSample[]; measure: Measure; pauses: readonly ShiftPause[] }>) {
  const { line, area } = drawingOf(samples, measure, pauses);
  return (
    <svg className={classes.drawing} viewBox={`0 0 ${String(CHART_SIDE)} ${String(CHART_SIDE)}`} preserveAspectRatio="none" aria-hidden>
      <path className={classes.area} d={area} />
      <path className={classes.line} d={line} vectorEffect="non-scaling-stroke" data-testid="computer-line" data-measure={measure} />
    </svg>
  );
});

const PERCENT = 100;
const percentOf = (share: number): string => `${String(share * PERCENT)}%`;

/** The sample the figures are read from, by what it is called: now, or its time. */
interface Shown {
  readonly label: string;
  readonly sample: ComputerSample;
}

interface MeasureProps {
  readonly measure: Measure;
  readonly use: ComputerUse;
  readonly pauses: readonly ShiftPause[];
  readonly axis: TimeAxis;
  readonly when: (at: number) => string;
  readonly say: FigureWords;
  readonly shown: Shown | null;
  /** The sample the person points at; null while they point at none. */
  readonly chosen: ComputerSample | null;
  readonly onChoose: (at: number | null) => void;
}

/** One measure: its figures beside its line, and what they are read against. */
const MeasureRow = ({ measure, use, pauses, axis, when, say, shown, chosen, onChoose }: MeasureProps) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { dir } = useDirection();
  const peak = peakOf(use.samples, measure);
  const chosenValue = figureOf(chosen, measure);
  // The processor is measured from one sample to the next, so the first of a running shift has no figure of it yet.
  const awaited = measure === "processor" && use.now !== null && use.samples.length === 1;
  const against: Readonly<Record<Measure, string | null>> = {
    memory: use.computer.memory === null ? null : t("computer.has", { amount: say("memory", use.computer.memory) }),
    processor: use.computer.cores === null ? null : t("computer.has", { amount: say("processor", use.computer.cores) }),
    disk: t("computer.folders"),
    agents: use.samples.some((sample) => sample.insideSession) ? t("computer.insideSession") : null,
  };
  const point = (event: PointerEvent<HTMLDivElement>) => {
    const { left, width } = event.currentTarget.getBoundingClientRect();
    const share = (event.clientX - left) / width;
    onChoose(axis.from + (dir === "rtl" ? 1 - share : share) * (axis.to - axis.from));
  };
  const figures = [
    ...(shown === null ? [] : [{ key: "shown", label: shown.label, value: figureOf(shown.sample, measure) }]),
    ...(peak === null ? [] : [{ key: "highest", label: t("computer.highest", { when: when(peak.at) }), value: figureOf(use.highest, measure) ?? peak.value }]),
  ];
  // Now comes first while the shift works; once it is over, the highest does, and a chosen time joins it.
  const ordered = use.now === null ? figures.toReversed() : figures;
  return (
    <section className={classes.row} data-testid="computer-measure" data-measure={measure}>
      <Stack gap={4}>
        <Group gap={6} wrap="nowrap">
          {MEASURE_ICONS[measure]}
          <Text component="h3" size="sm" fw={600}>
            {t(`computer.measures.${measure}`)}
          </Text>
        </Group>
        {peak === null ? (
          <Text size="sm" c="dimmed">
            {t(awaited ? "computer.empty.waiting" : "computer.unread")}
          </Text>
        ) : (
          <dl className={classes.figures}>
            {ordered.map(({ key, label, value }, index) => (
              <Figure key={key} label={label} words={say(measure, value)} unread={value === null} leads={index === 0} />
            ))}
          </dl>
        )}
        {against[measure] !== null && (
          <Text size="xs" c="dimmed">
            {against[measure]}
          </Text>
        )}
      </Stack>
      {peak !== null && (
        <div className={classes.plot} onPointerDown={point} onPointerMove={point} onPointerLeave={() => { onChoose(null); }}>
          <Line samples={use.samples} measure={measure} pauses={pauses} />
          <span className={classes.peak} style={{ insetInlineStart: percentOf(placeOf(axis, peak.at)), insetBlockStart: percentOf(1 - heightOf(peak.value, peak.value)) }} />
          {chosen !== null && <span className={classes.chosen} style={{ insetInlineStart: percentOf(placeOf(axis, chosen.at)) }} />}
          {chosen !== null && chosenValue !== null && (
            <span className={classes.dot} style={{ insetInlineStart: percentOf(placeOf(axis, chosen.at)), insetBlockStart: percentOf(1 - heightOf(chosenValue, peak.value)) }} />
          )}
        </div>
      )}
    </section>
  );
};

interface MeasuresProps {
  readonly use: ComputerUse;
  readonly pauses: readonly ShiftPause[];
  readonly axis: TimeAxis;
  /** When the figures were read from the core, in epoch milliseconds. */
  readonly readAt: number;
}

/**
 * The measures one under the other on one time axis. A time pointed at on any of the lines, or chosen
 * with the arrow keys, shows every figure as it was then.
 */
const Measures = ({ use, pauses, axis, readAt }: MeasuresProps) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const say = useFigureWords();
  const when = useWhen(axis);
  const [chosenAt, setChosenAt] = useState<number | null>(null);
  const { samples, now } = use;
  const chosen = chosenAt === null ? null : closestTo(samples, chosenAt);
  const shownNow = now === null ? null : { label: readAt - now.at <= NOW_FOR_MS ? t("computer.now") : when(now.at), sample: now };
  const shown = chosen === null ? shownNow : { label: when(chosen.at), sample: chosen };
  const last = samples.length - 1;
  const told = chosen ?? samples[last];
  const figureWords = (sample: ComputerSample) => (measure: Measure): string => {
    const name = t(`computer.measures.${measure}`);
    return `${name}: ${say(measure, figureOf(sample, measure))}`;
  };
  return (
    <div className={classes.board}>
      {last > 0 && told !== undefined && (
        <input
          type="range"
          className={classes.moment}
          min={0}
          max={last}
          value={samples.indexOf(told)}
          aria-label={t("computer.moment")}
          aria-valuetext={[when(told.at), ...MEASURES.map(figureWords(told))].join(", ")}
          onChange={(event) => { setChosenAt(samples[Number(event.currentTarget.value)]?.at ?? null); }}
          onBlur={() => { setChosenAt(null); }}
        />
      )}
      {MEASURES.map((measure) => (
        <MeasureRow key={measure} measure={measure} use={use} pauses={pauses} axis={axis} when={when} say={say} shown={shown} chosen={chosen} onChoose={setChosenAt} />
      ))}
      <div className={classes.row}>
        <Group className={classes.axis} justify={last > 0 ? "space-between" : "center"}>
          <Text size="xs" c="dimmed">
            {when(axis.from)}
          </Text>
          {last > 0 && (
            <Text size="xs" c="dimmed">
              {when(axis.to)}
            </Text>
          )}
        </Group>
      </div>
    </div>
  );
};

/** What a shift with no figures says: they are about to come, the recording is off, or nothing was recorded of it. */
const emptyWords = (use: ComputerUse, shift: ShiftDetail): "waiting" | "off" | "nothing" => {
  if (isOver(shift)) return "nothing";
  if (!use.recording) return "off";
  return shift.state === SHIFT_STATES.armed ? "waiting" : "nothing";
};

/** The figures of a shift, or what it says in their place, with the way to the setting that records them. */
const Recorded = ({ projectId, shift, use, readAt }: Readonly<{ projectId: string; shift: ShiftDetail; use: ComputerUse; readAt: number }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const navigate = useNavigate();
  const axis = axisOf(use.samples);
  // A shift that is over takes no more settings; its project's are what the next one starts from.
  const settingPath = isOver(shift) ? projectSettingPath(projectId, RECORDING_SETTING) : shiftSettingPath(projectId, shift.id, RECORDING_SETTING);
  if (axis === null) {
    const action = { label: t("computer.openSetting"), onClick: () => void navigate(settingPath) };
    return <StateView state={{ kind: "empty", message: t(`computer.empty.${emptyWords(use, shift)}`), ...(use.recording ? {} : { action }) }} />;
  }
  return (
    <Stack gap="lg">
      <Text size="sm" c="dimmed">
        {t("computer.about")}
      </Text>
      {!use.recording && !isOver(shift) && (
        <Group gap="sm">
          <Text size="sm">{t("computer.stopped")}</Text>
          <Anchor component={Link} to={settingPath} size="sm">
            {t("computer.openSetting")}
          </Anchor>
        </Group>
      )}
      <Measures use={use} pauses={shift.history?.pauses ?? NO_PAUSES} axis={axis} readAt={readAt} />
    </Stack>
  );
};

/** What one shift uses of the computer: each figure now and at its highest, and how it went over the whole shift. */
export const ComputerUsePanel = ({ projectId, shift, query }: Readonly<{ projectId: string; shift: ShiftDetail; query: UseQueryResult<ComputerUse | null> }>) => (
  <QueryState isPending={query.isPending} error={query.error} hasData={query.data !== undefined} onRetry={() => void query.refetch()}>
    {query.data != null && <Recorded projectId={projectId} shift={shift} use={query.data} readAt={query.dataUpdatedAt} />}
  </QueryState>
);
