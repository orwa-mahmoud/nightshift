import { useHostName } from "@shared/agents/use-host-name";
import { BRANCH_NAMED_BY, SHIFT_PLACES, SHIFT_STATES, SHIFT_WATCH, type ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { IconArchive, IconCalendarTime, IconEye, IconEyeOff, IconGitBranch } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { neverWorked, type ShiftPace } from "./shift-insights";
import classes from "./shift.module.css";

const FACT_ICON = 16;

/** One fact of a shift: its icon and what it is, then the fact, and a quiet line on what it means. */
const Fact = ({ icon, name, note, children, ...data }: Readonly<{ icon: ReactNode; name: string; note?: string; children: ReactNode } & Record<`data-${string}`, string>>) => (
  <div className={classes.fact} {...data}>
    <dt>
      <span className={classes.factIcon} aria-hidden>{icon}</span>
      {name}
    </dt>
    <dd>
      {children}
      {note !== undefined && (
        <Text component="span" display="block" size="xs" c="dimmed">
          {note}
        </Text>
      )}
    </dd>
  </div>
);

/** When a shift ran, since when while it runs, else from when to when, and when it was archived; nothing for one nobody worked or archived. */
export const ShiftWhen = ({ shift, pace }: Readonly<{ shift: ShiftDetail; pace: ShiftPace }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const ran = pace.startAt === null || pace.endAt === null || neverWorked(shift) ? null : { from: pace.startAt, to: pace.endAt };
  const running = shift.state === SHIFT_STATES.armed && shift.gone === undefined;
  return (
    <dl className={classes.facts} data-testid="shift-when">
      {ran !== null && (
        <Fact icon={<IconCalendarTime size={FACT_ICON} />} name={t("facts.when")}>
          {running ? t("item.since", { time: format.dateTime(ran.from) }) : format.range(ran.from, ran.to)}
        </Fact>
      )}
      {shift.place === SHIFT_PLACES.filed && (
        <Fact icon={<IconArchive size={FACT_ICON} />} name={t("archived")} data-testid="archived">
          {shift.filedOn === null ? t("facts.noDate") : format.calendarDate(shift.filedOn)}
        </Fact>
      )}
    </dl>
  );
};

/** A shift's branch and its watchman, each under its own name; nothing for one that has none of them. */
export const ShiftFacts = ({ shift }: Readonly<{ shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const hostName = useHostName();
  return (
    <dl className={classes.facts} data-testid="shift-facts">
      {shift.branch !== undefined && (
        <Fact icon={<IconGitBranch size={FACT_ICON} />} name={t("facts.branch")} data-testid="shift-branch" {...(shift.branch.namedBy === BRANCH_NAMED_BY.default ? { note: t("facts.branchDefault") } : {})}>
          <bdi dir="ltr">{shift.branch.name}</bdi>
        </Fact>
      )}
      {shift.watchman !== undefined && (
        <Fact icon={<IconEye size={FACT_ICON} />} name={t("facts.watchman")} note={t("facts.watchmanDoes", { agent: hostName(shift.watchman.host) })} data-testid="shift-watchman">
          {t("facts.watchmanOn", { minutes: shift.watchman.everyMinutes })}
        </Fact>
      )}
      {shift.watch === SHIFT_WATCH.off && (
        <Fact icon={<IconEyeOff size={FACT_ICON} />} name={t("facts.watchman")} data-testid="shift-watchman">
          {t("facts.watchmanOff")}
        </Fact>
      )}
    </dl>
  );
};
