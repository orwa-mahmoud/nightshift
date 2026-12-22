import type { Assignment, CompetitionChange, PlanCompetition, PlanItem } from "@contracts/plans";
import { CANDIDATES_MAX, PLAN_PLACES } from "@contracts/plans";
import { COMPETITION_PACES } from "@contracts/shifts";
import { STRATEGIES, type Strategy } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Select, Stack, Switch, Text } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useFormat } from "@shared/format";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { StateView } from "@shared/ui/StateView";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "../action-keys";
import { Count } from "../SettingRow";
import { AddAgent } from "./AddAgent";
import { AssignmentRow } from "./AssignmentRow";
import { usePlanInHand } from "./context";
import { numbered } from "./Fallbacks";
import type { LineRef } from "./lines";
import { seatSaid } from "./said";
import { useLine } from "./use-line";
import { useReturnFocus } from "./use-return-focus";
import { useAgentWords } from "./use-words";

const ONCE = "once";
const COMPARED = "compared";
/** What a competition starts with, and the size of a group when groups are first chosen. */
const FIRST_CANDIDATES = 2;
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
  const { list, askFocus } = useReturnFocus(writing || pending);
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
  const pickStrategy = (value: string | null) => {
    const next = STRATEGY_LIST.find((each) => each === value);
    if (next !== undefined) change({ strategy: next });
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
      <Select
        size="xs"
        maw={320}
        label={t("competition.strategy.label")}
        data={STRATEGY_LIST.map((each) => ({ value: each, label: t(`competition.strategy.${each}.name`), disabled: each !== STRATEGIES.coordinator && each !== strategy && voteNeeds() !== null }))}
        value={strategy}
        placeholder={t("agents.problems.choose")}
        error={unworkable === null ? undefined : t(`competition.unworkable.${unworkable.kind}`, { words: unworkable.words ?? "" })}
        onChange={pickStrategy}
        allowDeselect={false}
        disabled={busy}
        data-testid="judging-strategy"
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

/** Names the agents a competition with `count` candidates has no place for any more: those of the candidates past it, and every one once it is no competition. */
const useLeftOut = (projectId: string, item: PlanItem) => {
  const { role, nameOf } = useAgentWords(projectId);
  const nameAt = (line: LineRef, said: Assignment | null): string[] => {
    if (said === null) return [];
    const seat = seatSaid(said);
    return [seat === null ? role(line) : `${role(line)}: ${nameOf(seat)}`];
  };
  return (count: number): string[] => {
    if (item.competition === null) return [];
    const isOver = count < FIRST_CANDIDATES;
    const { candidates, judge } = item.competition;
    return [
      ...numbered(candidates).flatMap(({ said, entry }) => (isOver || entry > count ? nameAt({ place: PLAN_PLACES.candidate, item: item.number, entry }, said) : [])),
      ...numbered(isOver ? judge.agents : []).flatMap(({ said, entry }) => nameAt({ place: PLAN_PLACES.judge, item: item.number, entry }, said)),
    ];
  };
};

/**
 * Whether an item is built once or as a competition: how many candidates, how they are paced, who
 * builds each, who judges them and how the winner is found. Each is written as it is chosen; a
 * number that takes named agents out of the plan is asked about first.
 */
export const Competition = ({ item, openAsk }: Readonly<{ item: PlanItem; openAsk?: number | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan } = usePlanInHand();
  const saving = useActionClick(PLAN_ACTIONS.compete);
  const { competition } = item;
  const change = (next: CompetitionChange) => { saving.send({ projectId, planKey: plan.key, item: item.id ?? item.number, ...next }); };
  const format = useFormat();
  const leftOutBy = useLeftOut(projectId, item);
  /** A number of candidates that waits for a yes, with the agents it takes out. */
  const [asking, setAsking] = useState<{ readonly count: number; readonly out: readonly string[] } | null>(null);
  /** Goes up with each answer, so the number shows what the plan says again. */
  const [answers, setAnswers] = useState(0);
  const changeCount = (count: number) => {
    const out = leftOutBy(count);
    if (out.length === 0) change({ count });
    else setAsking({ count, out });
  };
  const pickPace = (value: string | null) => {
    const pace = PACES.find((each) => each === value);
    if (pace !== undefined) change({ pace, ...(pace === COMPETITION_PACES.groups ? { groupSize: FIRST_GROUP } : {}) });
  };
  return (
    <Stack gap="xs" data-testid="competition">
      <Group gap="xs" align="flex-end">
        <Select
          size="xs"
          w={240}
          label={t("competition.label")}
          data={[{ value: ONCE, label: t("competition.once") }, { value: COMPARED, label: t("competition.compared") }]}
          value={competition === null ? ONCE : COMPARED}
          onChange={(value) => { if ((value === COMPARED) !== (competition !== null)) changeCount(value === COMPARED ? FIRST_CANDIDATES : 1); }}
          allowDeselect={false}
          disabled={saving.pending}
        />
        {competition !== null && (
          <>
            <Count key={answers} label={t("competition.count")} value={competition.count} unit={t("competition.candidates")} min={FIRST_CANDIDATES} max={CANDIDATES_MAX} saving={saving.pending} onSave={changeCount} />
            <Select size="xs" w={200} label={t("competition.pace.label")} data={PACES.map((pace) => ({ value: pace, label: t(`competition.pace.${pace}`) }))} value={competition.pace} onChange={pickPace} allowDeselect={false} disabled={saving.pending} />
            {competition.groupSize !== null && <Count label={t("competition.pace.size")} value={competition.groupSize} unit={t("competition.pace.atOnce")} saving={saving.pending} onSave={(groupSize) => { change({ pace: COMPETITION_PACES.groups, groupSize }); }} />}
          </>
        )}
      </Group>
      <Text size="xs" c="dimmed">{t(competition === null ? "competition.onceSays" : "competition.comparedSays")}</Text>
      {saving.problem !== null && <StateView state={{ kind: "failed", message: saving.problem }} />}
      {asking !== null && (
        <ConfirmDialog
          opened
          title={t("competition.takeOut.title")}
          body={t("competition.takeOut.body", { who: format.list(asking.out) })}
          action={t("competition.takeOut.go")}
          onClose={() => { setAsking(null); setAnswers((before) => before + 1); }}
          onConfirm={() => { change({ count: asking.count }); }}
        />
      )}
      {competition !== null && (
        <>
          <Stack gap="xs">
            {numbered(competition.candidates).map(({ key, entry }) => (
              <AssignmentRow key={key} line={{ place: PLAN_PLACES.candidate, item: item.number, entry }} {...(openAsk === undefined ? {} : { openAsk })} />
            ))}
          </Stack>
          <Judges item={item.number} competition={competition} change={change} pending={saving.pending} />
        </>
      )}
    </Stack>
  );
};
