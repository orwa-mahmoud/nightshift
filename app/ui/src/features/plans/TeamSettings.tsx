import type { HelperSeats, PlanHelpers, PlanTeam } from "@contracts/plans";
import { RUN_CHOICE_SOURCES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Group, Select, Stack, Text } from "@mantine/core";
import { ModelFlag } from "@shared/agents/ModelFlag";
import type { ModelChoice } from "@shared/agents/use-agents";
import { useActionClick } from "@shared/catalog/use-action-click";
import { StateView } from "@shared/ui/StateView";
import { IconX } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { choiceOfSeat, seatOfChoice } from "./api";
import { PLAN_ACTIONS } from "./PlanActions";
import { Count, SettingRow } from "./SettingRow";
import { useSeatName } from "@shared/agents/use-seat-name";

const [FROM_PLAN, , BUILT_IN] = RUN_CHOICE_SOURCES;
const HELP = { none: "none", some: "some" } as const;
/** What a plan starts at when it first asks for helpers. */
const FIRST_HELPERS = 2;

/** Whether a plan asks for helpers, as the picker says it; null while it leaves that to its contract. */
const helpChosen = (helpers: PlanHelpers | null): string | null => {
  if (helpers === null) return null;
  return helpers.atOnce === 0 ? HELP.none : HELP.some;
};

const inAll = (seats: readonly HelperSeats[]): number => seats.reduce((sum, { count }) => sum + count, 0);

/**
 * Who works the plan's run: the agent that coordinates it, how many helpers may work at once, and
 * which agents they are. Each is written on the plan as it is chosen.
 */
export const TeamSettings = ({ projectId, planKey, team, mainChoices, helperChoices }: Readonly<{ projectId: string; planKey: string; team: PlanTeam; mainChoices: readonly ModelChoice[]; helperChoices: readonly ModelChoice[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const saving = useActionClick(PLAN_ACTIONS.team);
  const nameOf = useSeatName(projectId);
  const { main, helpers } = team;
  const seats = helpers?.seats ?? [];
  const setHelpers = (next: PlanHelpers | null) => { saving.send({ projectId, planKey, helpers: next }); };
  const setSeats = (next: readonly HelperSeats[]) => { setHelpers({ atOnce: next.length === 0 ? (helpers?.atOnce ?? FIRST_HELPERS) : inAll(next), seats: next }); };
  const addSeat = (value: string | null) => {
    if (value === null) return;
    const known = seats.findIndex((each) => choiceOfSeat(each.seat) === value);
    setSeats(known === -1 ? [...seats, { count: 1, seat: seatOfChoice(value) }] : seats.map((each, index) => (index === known ? { ...each, count: each.count + 1 } : each)));
  };
  const helperSays = () => {
    if (helpers === null) return t("team.helpers.says.contract");
    return helpers.atOnce === 0 ? t("team.helpers.says.none") : t("team.helpers.says.some", { number: helpers.atOnce });
  };
  const mainValue = choiceOfSeat(main);
  const mainData = mainValue === null || mainChoices.some((choice) => choice.value === mainValue) ? [...mainChoices] : [{ value: mainValue, label: mainValue }, ...mainChoices];
  return (
    <Stack gap="md" data-testid="team-settings">
      <SettingRow label={t("team.main.label")} choice={{ value: main, source: main === null ? BUILT_IN : FROM_PLAN }} says={main === null ? t("team.main.says.none") : t("team.main.says.some", { agent: nameOf(main) })}>
        <Select
          aria-label={t("team.main.label")}
          size="xs"
          w={280}
          data={mainData}
          value={mainValue}
          placeholder={t("team.main.none")}
          onChange={(value) => { saving.send({ projectId, planKey, main: value === null ? null : seatOfChoice(value) }); }}
          clearable
          searchable
          disabled={saving.pending}
        />
        <ModelFlag seat={main} />
      </SettingRow>
      <SettingRow label={t("team.helpers.label")} choice={{ value: helpers, source: helpers === null ? BUILT_IN : FROM_PLAN }} says={helperSays()}>
        <Select
          aria-label={t("team.helpers.label")}
          size="xs"
          w={280}
          data={[{ value: HELP.none, label: t("team.helpers.none") }, { value: HELP.some, label: t("team.helpers.some") }]}
          value={helpChosen(helpers)}
          placeholder={t("team.helpers.contract")}
          onChange={(value) => { setHelpers(value === null ? null : { atOnce: value === HELP.none ? 0 : Math.max(helpers?.atOnce ?? 0, FIRST_HELPERS), seats: value === HELP.none ? [] : seats }); }}
          clearable
          disabled={saving.pending}
        />
        {helpers !== null && helpers.atOnce > 0 && <Count label={t("team.helpers.count")} value={helpers.atOnce} unit={t("team.helpers.atOnce")} onSave={(atOnce) => { setHelpers({ ...helpers, atOnce }); }} />}
      </SettingRow>
      {helpers !== null && helpers.atOnce > 0 && (
        <Stack gap="xs" data-testid="helper-seats">
          <Text size="sm" fw={500}>
            {t("team.models.label")}
          </Text>
          {seats.map((each, index) => (
            <Group key={choiceOfSeat(each.seat)} gap="xs" wrap="nowrap">
              <Count label={t("team.models.count", { model: nameOf(each.seat) })} value={each.count} unit="×" onSave={(count) => { setSeats(seats.map((seat, at) => (at === index ? { ...seat, count } : seat))); }} />
              <Text size="sm">{nameOf(each.seat)}</Text>
              <ActionIcon variant="subtle" size="sm" color="gray" aria-label={t("team.models.remove", { model: nameOf(each.seat) })} onClick={() => { setSeats(seats.filter((_, at) => at !== index)); }}>
                <IconX size={14} />
              </ActionIcon>
              <ModelFlag seat={each.seat} />
            </Group>
          ))}
          <Select aria-label={t("team.models.add")} placeholder={t("team.models.add")} size="xs" w={280} data={[...helperChoices]} value={null} onChange={addSeat} searchable disabled={saving.pending} />
          <Text size="xs" c="dimmed">
            {seats.length === 0 ? t("team.models.any") : t("team.models.named")}
          </Text>
        </Stack>
      )}
      {saving.problem !== null && <StateView state={{ kind: "failed", message: saving.problem }} />}
    </Stack>
  );
};
