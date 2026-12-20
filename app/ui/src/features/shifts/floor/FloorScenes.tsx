import { NAMESPACES } from "@core/constants";
import { SECOND_MS } from "@core/time";
import { Stack, Text } from "@mantine/core";
import { type ReactNode, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { energyAt, type FloorActivity } from "./activity";
import { useWorkerName } from "./FloorGlance";
import { COORDINATOR } from "./replay";
import { competitionAt, factsOf } from "./scene/competition-state";
import type { EnergyWindow } from "./scene/energy-state";
import { REVIEW_PHASES, type ReviewPhase, reviewAt, type ReviewState } from "./scene/review-state";
import { sceneAt, type SceneWords } from "./scene/shows";
import { clockAt, lasting, RUN_ON_MS, type Timing } from "./scene/timing";
import type { Stage } from "./stage";

/** What becomes of the candidate a competition chose. */
const AFTER_VERDICT: ReadonlySet<ReviewPhase> = new Set([REVIEW_PHASES.integrated, REVIEW_PHASES.checkFailed, REVIEW_PHASES.mergeFailed]);

/** The person's own clock by the second, while the shift is followed as it happens. */
const useNow = (runs: boolean): number => {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!runs) return undefined;
    setNow(Date.now());
    const timer = setInterval(() => { setNow(Date.now()); }, SECOND_MS);
    return () => { clearInterval(timer); };
  }, [runs]);
  return now;
};

const Section = ({ title, name, children }: Readonly<{ title: string; name: string; children: ReactNode }>) => (
  <Stack gap={2} data-testid={`floor-scenes-${name}`}>
    <Text size="xs" fw={600} c="dimmed" tt="uppercase">
      {title}
    </Text>
    {children}
  </Stack>
);

const Entry = ({ label, lines }: Readonly<{ label: string; lines: readonly string[] }>) => (
  <Text size="xs" data-testid="floor-scene">
    <Text span inherit fw={600}>
      {label}
    </Text>{" "}
    {lines.join(" ")}
  </Text>
);

/**
 * What the scenes show at the instant on screen, in words: the review or the competition at each desk,
 * and what is left of each allowance, who draws on it and who waits at its limit. It is worked out from
 * the same states the scenes draw, so it needs neither the drawing, nor its motion, nor its colours.
 */
export const FloorScenes = ({ activity, stage, timing, words }: Readonly<{ activity: FloorActivity; stage: Stage; timing: Timing; words: SceneWords }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const workerName = useWorkerName();
  const told = activity.reviews.size > 0 || activity.competitions.size > 0 || activity.readings.length > 0;
  const now = useNow(told && timing.kind === "live");
  const clock = clockAt(timing, { now, passed: timing.kind === "stands" ? RUN_ON_MS : 0, reducedMotion: false });
  const energy = useMemo(() => energyAt(activity, clock.at, words), [activity, clock.at, words]);
  const numberOf = new Map(stage.papers.map((paper) => [paper.itemId, paper.number]));

  const reviewWord = ({ phase, findings, approvedAt }: ReviewState & { readonly phase: Exclude<ReviewPhase, "working"> }): string => {
    if (phase === REVIEW_PHASES.found && findings?.serious === true) return t("floor.review.foundSerious");
    if (phase === REVIEW_PHASES.integrated && approvedAt === null) return t("floor.review.merged");
    return t(`floor.review.${phase}`);
  };
  const reviewLines = (state: ReviewState): readonly string[] => {
    const { phase, round } = state;
    if (phase === REVIEW_PHASES.working) return [];
    const said = reviewWord({ ...state, phase });
    return round > 1 ? [said, t("floor.review.round", { round })] : [said];
  };
  const linesAt = (itemId: string): readonly string[] => {
    const kind = sceneAt(activity, itemId, clock.at);
    const review = reviewAt(activity.reviews.get(itemId) ?? [], clock.at);
    if (kind === "review") return reviewLines(review);
    const record = activity.competitions.get(itemId);
    if (kind === null || record === undefined) return [];
    return [...factsOf(competitionAt(record, { at: clock.at, gesture: lasting(clock, 1) })).map(words.say), ...(AFTER_VERDICT.has(review.phase) ? reviewLines(review) : [])];
  };
  const desks = stage.desks.flatMap(({ itemId }) => {
    const lines = itemId === null ? [] : linesAt(itemId);
    return itemId === null || lines.length === 0 ? [] : [{ itemId, lines }];
  });

  const windowLine = ({ label, remaining, availability, stale, resetsAt }: EnergyWindow): string => {
    const resetWords = resetsAt !== null && resetsAt > clock.at ? words.energy.resetsIn(resetsAt - clock.at) : words.energy.resetDue;
    const reset = resetsAt === null ? "" : resetWords;
    const left = remaining === null ? words.energy.unknown : words.energy.remaining(remaining);
    const named = `${label}: ${left}`;
    return `${[named, availability === "limited" ? words.energy.limited : "", stale ? words.energy.stale : "", reset].filter((part) => part !== "").join(" · ")}.`;
  };
  /** Everyone at a desk who draws on an allowance, or on one not known for null, or only those who wait at its limit. */
  const drawing = (dispenserId: string | null, waiting: boolean): string =>
    stage.actors.flatMap(({ workerId, role, number: own, seat }) => {
      const draw = workerId === null ? undefined : energy.draws.get(workerId);
      if (role === null || seat === null || (draw?.dispenserId ?? null) !== dispenserId || (waiting && (draw?.waitsSince ?? null) === null)) return [];
      const number = numberOf.get(seat.deskId);
      const who = workerName({ role, number: own });
      return [role === COORDINATOR || number === undefined ? who : t("floor.onItem", { who, number })];
    }).join(", ");

  const unread = energy.dispensers.length === 0 ? "" : drawing(null, false);

  if (desks.length === 0 && energy.dispensers.length === 0) return null;
  return (
    <Stack gap="xs" data-testid="floor-scenes">
      {desks.length > 0 && (
        <Section name="desks" title={t("floor.atDesks")}>
          {desks.map(({ itemId, lines }) => <Entry key={itemId} label={t("floor.item", { number: numberOf.get(itemId) ?? itemId })} lines={lines} />)}
        </Section>
      )}
      {energy.dispensers.length > 0 && (
        <Section name="energy" title={t("floor.energy.title")}>
          {energy.dispensers.map(({ id, label, windows }) => {
            const [users, waiting] = [drawing(id, false), drawing(id, true)];
            return <Entry key={id} label={label} lines={[...windows.map(windowLine), ...(users === "" ? [] : [t("floor.energy.draws", { who: users })]), ...(waiting === "" ? [] : [t("floor.energy.waits", { who: waiting })])]} />;
          })}
          {unread !== "" && (
            <Text size="xs" data-testid="floor-scene">
              {t("floor.energy.unreadBy", { who: unread })}
            </Text>
          )}
        </Section>
      )}
    </Stack>
  );
};
