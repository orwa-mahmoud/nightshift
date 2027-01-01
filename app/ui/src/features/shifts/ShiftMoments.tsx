import type { ShiftDetail } from "@contracts/shifts";
import { TIMELINE_KINDS } from "@contracts/timeline";
import type { NightEvent } from "./night";
import { HelperLine } from "./HelperLine";
import { plainWords } from "@shared/markdown/parse";
import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { DESTINATION_KINDS } from "@contracts/delegation";
import { Anchor, Badge, Box, Group, Paper, Stack, Text, UnstyledButton } from "@mantine/core";
import type { ProjectDecision } from "@shared/decisions/answer";
import type { OpensDecision } from "@shared/decisions/DecisionCard";
import { useFormat } from "@shared/format";
import { projectPlanPath, projectRecordPath } from "@shared/project-tabs";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import { memo, useDeferredValue, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { useChangedBy } from "./use-changed-by";
import { useWorkerName } from "./floor/FloorGlance";
import { byDay, isListChange, markOfMoment } from "./moments";
import type { ShiftDecisions } from "./shift-decisions";
import moments from "./moments.module.css";
import classes from "./shift.module.css";
import { InlineText } from "@shared/markdown/InlineText";

/** How many moments stand on the page's first paint; the rest of a longer shift follows them. */
const FIRST_DRAWN = 100;

interface MomentProps {
  readonly event: NightEvent;
  readonly projectId: string;
  /** The number of the item it is about; undefined for one about the whole shift. */
  readonly itemNumber: number | undefined;
  /** The decision it is about, and what a press on it does. */
  readonly decision: ProjectDecision | undefined;
  readonly onOpen: OpensDecision | undefined;
  /** Opens the changes of the item it changed; undefined for any other moment, and where none are kept. */
  readonly onOpenChanges: ((itemId: string) => void) | undefined;
  /** Whether the records no longer hold the decision it names. */
  readonly missing: boolean;
}

/** One moment. A running shift adds to its list all the time, and only the moments that changed are drawn again: a long one has thousands. */
const Moment = memo(function Moment({ projectId, event, itemNumber, decision, onOpen, onOpenChanges, missing }: MomentProps) {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const workerName = useWorkerName();
  const whoSaid = useChangedBy();
  const { wentTo = null } = event;
  const mark = markOfMoment(event);
  const MarkIcon = mark.icon;
  const listChange = isListChange(event.kind);
  const about = [event.left === null ? null : t(`floor.left.${event.left}`), listChange ? null : event.said, event.title].filter((part) => part !== null).join(" · ");
  const words = about === "" ? (decision?.title ?? "") : about;
  const { helper, itemId } = event;
  const opens = (() => {
    if (decision !== undefined) return () => { onOpen?.(decision); };
    return onOpenChanges === undefined || itemId === null ? undefined : () => { onOpenChanges(itemId); };
  })();
  return (
    <Box component="li" className={moments.moment} __vars={{ "--mark": `var(--mantine-color-${mark.colour}-6)`, "--mark-words": `var(--mantine-color-${mark.colour}-text)`, "--mark-soft": `var(--mantine-color-${mark.colour}-light)` }} data-kind={event.kind}>
      <Text size="xs" c="dimmed" className={moments.time}>
        {format.time(event.at)}
      </Text>
      <span className={moments.marker} aria-hidden>
        <MarkIcon size={14} stroke={2} />
      </span>
      <div className={moments.body}>
        <Group gap={8} wrap="nowrap">
          <Text size="sm" fw={600} className={moments.kind}>
            {helper === undefined ? t(`floor.kinds.${event.kind}`) : t("helper.noticed")}
          </Text>
          {event.role !== null && (
            <Text size="sm" style={{ flex: "none" }} data-testid="moment-agent">
              {workerName({ role: event.role, number: event.number })}
            </Text>
          )}
          {itemNumber !== undefined && helper === undefined && (
            <Badge size="xs" variant="light" color="gray" style={{ flex: "none" }}>
              {t("floor.item", { number: itemNumber })}
            </Badge>
          )}
        </Group>
        {helper !== undefined && <HelperLine helper={helper} itemNumber={itemNumber} />}
        {words !== "" && opens === undefined && helper === undefined && (
          <Text size="sm" c="dimmed" lineClamp={2} dir="auto" title={plainWords(words)} className={classNames(surfaces.ownWords, moments.about)}>
            <InlineText text={words} />
          </Text>
        )}
        {opens !== undefined && (
          <UnstyledButton className={moments.opens} title={plainWords(words)} onClick={opens}>
            <Text component="span" size="sm" lineClamp={2} dir="auto" className={classNames(surfaces.ownWords, moments.about)}>
              <InlineText text={words} />
            </Text>
          </UnstyledButton>
        )}
        {listChange && (event.said !== null || wentTo !== null) && (
          <Text size="xs" c="dimmed" data-testid="list-change">
            {event.said !== null && whoSaid(event.said)}
            {event.said !== null && wentTo !== null && " · "}
            {wentTo !== null && <Anchor component={Link} to={wentTo.kind === "plan" ? projectPlanPath(projectId, wentTo.id) : projectRecordPath(projectId, "drafts", DESTINATION_KINDS.draft, wentTo.id)} size="xs">{t(`later.wentTo.${wentTo.kind}`, { name: plainWords(wentTo.name) })}</Anchor>}
          </Text>
        )}
        {missing && (
          <Text size="xs" c="dimmed" data-testid="moment-missing">{t("decisionMissing")}</Text>
        )}
      </div>
    </Box>
  );
});

/** The shift's moments in order, as the floor replays them: under each day, a time, a marked kind and what it was about. A decision's moment opens the decision. */
export const ShiftMoments = ({ projectId, shift, events, decisions, empty, onOpenDecision, onOpenChanges }: Readonly<{ projectId: string; shift: ShiftDetail; events: readonly NightEvent[]; decisions: ShiftDecisions; empty: string; onOpenDecision: OpensDecision; onOpenChanges?: (itemId: string) => void }>) => {
  const format = useFormat();
  const whole = useDeferredValue(true, false);
  // A noticed agent is one row, which says when it ended as well.
  const told = useMemo(() => events.filter(({ kind, helper }) => helper === undefined || kind === TIMELINE_KINDS.agentJoined), [events]);
  const days = useMemo(() => byDay(whole ? told : told.slice(0, FIRST_DRAWN)), [whole, told]);
  const numbers = new Map(shift.items.map((item) => [item.id, item.number]));
  const changed = new Set(shift.items.flatMap((item) => ((item.changes ?? 0) > 0 ? [item.id] : [])));
  const byId = new Map(decisions.decisions.map((decision) => [decision.id, decision]));
  const missing = new Set(decisions.missing.map(({ id }) => id));
  if (events.length === 0) return <StateView state={{ kind: "empty", message: empty }} />;
  return (
    <Paper className={classNames(classes.panel, surfaces.solid)}>
      <Stack gap="lg">
        {days.map(({ day, events: ofDay }) => (
          <section key={day} className={moments.day}>
            <Text component="h3" className={moments.dayHeading}>
              {ofDay[0] === undefined ? day : format.day(ofDay[0].at)}
            </Text>
            <ol className={moments.list}>
              {ofDay.map((event) => {
                const decision = byId.get(event.decisionId ?? "");
                return <Moment key={event.id} projectId={projectId} event={event} itemNumber={numbers.get(event.itemId ?? "")} decision={decision} onOpen={decision === undefined ? undefined : onOpenDecision} onOpenChanges={event.kind === TIMELINE_KINDS.itemChanged && changed.has(event.itemId ?? "") ? onOpenChanges : undefined} missing={missing.has(event.decisionId ?? "")} />;
              })}
            </ol>
          </section>
        ))}
      </Stack>
    </Paper>
  );
};
