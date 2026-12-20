import type { CompetitionChange, PlanCompetition, PlanItem } from "@contracts/plans";
import { PLAN_PLACES } from "@contracts/plans";
import { COMPETITION_PACES } from "@contracts/shifts";
import { STRATEGIES } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { Group, Select, Stack, Switch, Text } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "../action-keys";
import { Count } from "../SettingRow";
import { AddAgent } from "./AddAgent";
import { AssignmentRow } from "./AssignmentRow";
import { usePlanInHand } from "./context";
import { numbered } from "./Fallbacks";
import { useLine } from "./use-line";

const ONCE = "once";
const COMPARED = "compared";
/** What a competition starts with, and the size of a group when groups are first chosen. */
const FIRST_CANDIDATES = 2;
const FIRST_GROUP = 2;
const PACES = Object.values(COMPETITION_PACES);
const STRATEGY_LIST = Object.values(STRATEGIES);

/** Who judges the candidates, and how their word finds the winner: two choices, each its own. */
const Judges = ({ item, competition, change, pending }: Readonly<{ item: number; competition: PlanCompetition; change: (next: CompetitionChange) => void; pending: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan, choices } = usePlanInHand();
  const { write, pending: writing, problem } = useLine(projectId, plan);
  const { agents, person } = competition.judge;
  const strategy = competition.strategy ?? STRATEGIES.coordinator;
  const at = (entry: number) => ({ place: PLAN_PLACES.judge, item, entry }) as const;
  const busy = pending || writing;
  const pickStrategy = (value: string | null) => {
    const next = STRATEGY_LIST.find((each) => each === value);
    // The Coordinator casts no ballot in a vote.
    if (next !== undefined) change({ strategy: next, ...(next !== STRATEGIES.coordinator && competition.judge.coordinator ? { judge: { ...competition.judge, coordinator: false } } : {}) });
  };
  return (
    <Stack gap="xs" data-testid="judges">
      <Text size="sm" fw={500}>{t("competition.judges")}</Text>
      {agents.length === 0 && <Text size="xs" c="dimmed">{t("competition.noJudges")}</Text>}
      {numbered(agents).map(({ key, entry }) => (
        <AssignmentRow key={key} line={at(entry)} onRemove={() => { write(at(entry), null); }} />
      ))}
      <AddAgent label={t("competition.addJudge")} choices={choices.reviewer} disabled={busy} onAdd={(said) => { write(at(agents.length + 1), said); }} />
      <Select
        size="xs"
        maw={320}
        label={t("competition.strategy.label")}
        data={STRATEGY_LIST.map((each) => ({ value: each, label: t(`competition.strategy.${each}.name`), disabled: each !== STRATEGIES.coordinator && agents.length === 0 }))}
        value={strategy}
        onChange={pickStrategy}
        allowDeselect={false}
        disabled={busy}
        comboboxProps={{ withinPortal: false }}
        data-testid="judging-strategy"
      />
      <Text size="xs" c="dimmed">
        {t(`competition.strategy.${strategy}.says`)} {agents.length === 0 ? t("competition.votesNeedJudges") : ""}
      </Text>
      <Switch
        size="xs"
        label={t("competition.person")}
        checked={person}
        disabled={busy}
        onChange={(event) => { const last = event.currentTarget.checked; change({ judge: { ...competition.judge, person: last, coordinator: agents.length === 0 ? !last : competition.judge.coordinator } }); }}
      />
      {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
    </Stack>
  );
};

/**
 * Whether an item is built once or as a competition: how many candidates, how they are paced, who
 * builds each, who judges them and how the winner is found. Each is written as it is chosen.
 */
export const Competition = ({ item, openAsk }: Readonly<{ item: PlanItem; openAsk?: number | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan } = usePlanInHand();
  const saving = useActionClick(PLAN_ACTIONS.compete);
  const { competition } = item;
  const change = (next: CompetitionChange) => { saving.send({ projectId, planKey: plan.key, item: item.id ?? item.number, ...next }); };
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
          onChange={(value) => { if ((value === COMPARED) !== (competition !== null)) change({ count: value === COMPARED ? FIRST_CANDIDATES : 1 }); }}
          allowDeselect={false}
          disabled={saving.pending}
          comboboxProps={{ withinPortal: false }}
        />
        {competition !== null && (
          <>
            <Count label={t("competition.count")} value={competition.count} unit={t("competition.candidates")} min={FIRST_CANDIDATES} onSave={(count) => { change({ count }); }} />
            <Select size="xs" w={200} label={t("competition.pace.label")} data={PACES.map((pace) => ({ value: pace, label: t(`competition.pace.${pace}`) }))} value={competition.pace} onChange={pickPace} allowDeselect={false} disabled={saving.pending} comboboxProps={{ withinPortal: false }} />
            {competition.groupSize !== null && <Count label={t("competition.pace.size")} value={competition.groupSize} unit={t("competition.pace.atOnce")} onSave={(groupSize) => { change({ pace: COMPETITION_PACES.groups, groupSize }); }} />}
          </>
        )}
      </Group>
      <Text size="xs" c="dimmed">{t(competition === null ? "competition.onceSays" : "competition.comparedSays")}</Text>
      {saving.problem !== null && <StateView state={{ kind: "failed", message: saving.problem }} />}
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
