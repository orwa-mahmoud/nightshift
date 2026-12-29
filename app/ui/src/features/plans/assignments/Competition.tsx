import type { CompetitionChange, PlanCompetition, PlanItem } from "@contracts/plans";
import { CANDIDATES_MAX, PLAN_PLACES } from "@contracts/plans";
import { COMPETITION_PACES } from "@contracts/shifts";
import { STRATEGIES, type Strategy } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { Button, Group, SegmentedControl, Select, Stack, Switch, Text } from "@mantine/core";
import { useListFocus } from "@shared/hooks/use-list-focus";
import { StateView } from "@shared/ui/StateView";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Count } from "../SettingRow";
import { AddAgent } from "./AddAgent";
import { AssignmentRow } from "./AssignmentRow";
import { usePlanInHand } from "./context";
import { numbered } from "./Fallbacks";
import { FIRST_CANDIDATES, useCompete } from "./use-compete";
import { useLine } from "./use-line";
import { type NamedAgent, useTakeOut } from "./use-take-out";
import { WaysToDecide } from "./WaysToDecide";

const ONCE = "once";
const COMPARED = "compared";
/** The size of a group when groups are first chosen. */
const FIRST_GROUP = 2;
const PACES = Object.values(COMPETITION_PACES);
const STRATEGY_LIST = Object.values(STRATEGIES);

/** How the winner is found with these Judges: what each of them does, who has the last word, and what happens when nobody wins a vote. */
const useHowItEnds = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (strategy: Strategy, judges: number, isPersons: boolean): string => {
    const whose = isPersons ? "person" : "coordinator";
    if (strategy === STRATEGIES.coordinator) return t(`competition.ends.${judges === 0 ? "compared" : "advised"}.${whose}`);
    const won = t(`competition.ends.${strategy}.${whose}`);
    // One Judge alone always settles it.
    if (judges < 2) return won;
    const isEven = judges % 2 === 0;
    const ending = t(`competition.ends.${isEven ? "evenVote" : "noWinner"}.${whose}`, { half: judges / 2 });
    return `${won} ${ending}`;
  };
};

/** Who judges the candidates, and how their word finds the winner: two choices, each its own. */
const Judges = ({ item, competition, change, pending }: Readonly<{ item: number; competition: PlanCompetition; change: (next: CompetitionChange) => void; pending: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan, choices } = usePlanInHand();
  const { write, pending: writing, problem } = useLine(projectId, plan);
  const howItEnds = useHowItEnds();
  const { list, askFocus } = useListFocus(writing || pending);
  const { agents, person, coordinator } = competition.judge;
  const { strategy, unworkable } = competition;
  const at = (entry: number) => ({ place: PLAN_PLACES.judge, item, entry }) as const;
  const busy = pending || writing;
  const isVote = strategy !== null && strategy !== STRATEGIES.coordinator;
  // Beside named Judges the Coordinator is one of them, and a vote has no place for it.
  const isBeside = coordinator && agents.length > 0;
  const voteNeeds = (): string | null => {
    if (agents.length === 0) return t("competition.votesNeedJudges");
    return isBeside ? t("competition.coordinatorVotes") : null;
  };
  return (
    <Stack gap="xs" data-testid="judges">
      <Stack gap="xs" ref={list} tabIndex={-1} role="group" aria-label={t("competition.judges")}>
        <Text size="sm" fw={500}>{t("competition.judges")}</Text>
        {agents.length === 0 && <Text size="xs" c="dimmed">{t("competition.noJudges")}</Text>}
        {numbered(agents).map(({ key, entry }) => (
          <AssignmentRow key={key} line={at(entry)} keptBecause={isVote && agents.length === 1 ? t("competition.lastJudge") : undefined} onRemove={() => { askFocus(); write(at(entry), null); }} />
        ))}
        {isBeside && (
          <Group gap="xs" data-testid="coordinator-judges">
            <Text size="sm">{t("competition.coordinatorJudges")}</Text>
            <Button size="compact-xs" variant="subtle" disabled={busy} onClick={() => { askFocus(); change({ judge: { coordinator: false } }); }}>{t("competition.leaveOut")}</Button>
          </Group>
        )}
      </Stack>
      <AddAgent label={t("competition.addJudge")} choices={choices.reviewer} disabled={busy} onAdd={(said) => { write(at(agents.length + 1), said); }} />
      <WaysToDecide
        label={t("competition.strategy.label")}
        ways={STRATEGY_LIST.map((each) => ({ value: each, name: t(`competition.strategy.${each}.name`), says: t(`competition.strategy.${each}.says`), disabled: each !== STRATEGIES.coordinator && each !== strategy && voteNeeds() !== null }))}
        value={strategy}
        error={unworkable === null ? undefined : t(`competition.unworkable.${unworkable.kind}`, { words: unworkable.words ?? "" })}
        onChange={(next) => { change({ strategy: next }); }}
        disabled={busy}
      />
      {strategy !== null && unworkable === null && <Text size="xs" c="dimmed" data-testid="how-it-ends">{howItEnds(strategy, agents.length, person)}</Text>}
      {voteNeeds() !== null && unworkable === null && <Text size="xs" c="dimmed">{voteNeeds()}</Text>}
      <Switch
        size="xs"
        label={t("competition.person")}
        checked={person}
        disabled={busy}
        onChange={(event) => { const last = event.currentTarget.checked; change({ judge: { person: last, ...(agents.length === 0 ? { coordinator: !last } : {}) } }); }}
      />
      {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
    </Stack>
  );
};

/** The agents an item's competition with `count` candidates has no place for any more: those of the candidates past it, and every one once it is no competition. */
const leftOut = ({ number, competition }: PlanItem, count: number): readonly NamedAgent[] => {
  if (competition === null) return [];
  const isOver = count < FIRST_CANDIDATES;
  return [
    ...numbered(competition.candidates).flatMap(({ said, entry }) => (said !== null && (isOver || entry > count) ? [{ line: { place: PLAN_PLACES.candidate, item: number, entry }, said }] : [])),
    ...numbered(isOver ? competition.judge.agents : []).flatMap(({ said, entry }) => (said === null ? [] : [{ line: { place: PLAN_PLACES.judge, item: number, entry }, said }])),
  ];
};

/**
 * Whether an item is built once or as a competition: how many candidates, how they are paced, who
 * builds each, who judges them and how the winner is found. Each is written as it is chosen; a
 * number that takes named agents out of the plan is asked about first.
 */
export const Competition = ({ item, builder }: Readonly<{ item: PlanItem; /** The line of the item's own Builder. */ builder: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId } = usePlanInHand();
  const { change, pending, problem } = useCompete(item);
  const { competition } = item;
  const { askFirst, answers, question } = useTakeOut(projectId);
  const changeCount = (count: number) => { askFirst(leftOut(item, count), () => { change({ count }); }); };
  const pickPace = (value: string | null) => {
    const pace = PACES.find((each) => each === value);
    if (pace !== undefined) change({ pace, ...(pace === COMPETITION_PACES.groups ? { groupSize: FIRST_GROUP } : {}) });
  };
  return (
    <Stack gap="xs" data-testid="competition">
      <Text size="sm" fw={500}>{t("competition.label")}</Text>
      <Group gap="xs" align="flex-end">
        <SegmentedControl
          size="xs"
          aria-label={t("competition.label")}
          data={[{ value: ONCE, label: t("competition.once") }, { value: COMPARED, label: t("competition.compared") }]}
          value={competition === null ? ONCE : COMPARED}
          onChange={(value) => { if ((value === COMPARED) !== (competition !== null)) changeCount(value === COMPARED ? FIRST_CANDIDATES : 1); }}
          disabled={pending}
        />
        {competition !== null && (
          <>
            <Count key={answers} autoFocus={answers > 0} label={t("competition.count")} value={competition.count} unit={t("competition.candidates")} min={FIRST_CANDIDATES} max={CANDIDATES_MAX} saving={pending} onSave={changeCount} />
            <Select size="xs" w={200} label={t("competition.pace.label")} data={PACES.map((pace) => ({ value: pace, label: t(`competition.pace.${pace}`) }))} value={competition.pace} onChange={pickPace} allowDeselect={false} disabled={pending} />
            {competition.groupSize !== null && <Count label={t("competition.pace.size")} value={competition.groupSize} unit={t("competition.pace.atOnce")} saving={pending} onSave={(groupSize) => { change({ pace: COMPETITION_PACES.groups, groupSize }); }} />}
          </>
        )}
      </Group>
      <Text size="xs" c="dimmed">{t(competition === null ? "competition.onceSays" : "competition.comparedSays")}</Text>
      {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
      {question}
      {builder}
      {competition !== null && (
        <>
          <Stack gap="xs">
            {numbered(competition.candidates).map(({ key, entry }) => (
              <AssignmentRow key={key} line={{ place: PLAN_PLACES.candidate, item: item.number, entry }} />
            ))}
          </Stack>
          <Judges item={item.number} competition={competition} change={change} pending={pending} />
        </>
      )}
    </Stack>
  );
};
