import type { BuilderSeats, PlanBuilders, PlanTeam } from "@contracts/plans";
import { SHIFT_CHOICE_SOURCES } from "@contracts/plans";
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

const [FROM_PLAN, , BUILT_IN] = SHIFT_CHOICE_SOURCES;
const HELP = { none: "none", some: "some" } as const;
/** What a plan starts at when it first asks for Builders. */
const FIRST_BUILDERS = 2;

/** Whether a plan asks for Builders, as the picker says it; null while it leaves that to its contract. */
const helpChosen = (builders: PlanBuilders | null): string | null => {
  if (builders === null) return null;
  return builders.atOnce === 0 ? HELP.none : HELP.some;
};

const inAll = (seats: readonly BuilderSeats[]): number => seats.reduce((sum, { count }) => sum + count, 0);

/**
 * Who works the plan's run: the agent that coordinates it, how many builders may work at once, and
 * which agents they are. Each is written on the plan as it is chosen.
 */
export const TeamSettings = ({ projectId, planKey, team, coordinatorChoices, builderChoices }: Readonly<{ projectId: string; planKey: string; team: PlanTeam; coordinatorChoices: readonly ModelChoice[]; builderChoices: readonly ModelChoice[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const saving = useActionClick(PLAN_ACTIONS.team);
  const nameOf = useSeatName(projectId);
  const { coordinator, builders } = team;
  const seats = builders?.seats ?? [];
  const setBuilders = (next: PlanBuilders | null) => { saving.send({ projectId, planKey, builders: next }); };
  const setSeats = (next: readonly BuilderSeats[]) => { setBuilders({ atOnce: next.length === 0 ? (builders?.atOnce ?? FIRST_BUILDERS) : inAll(next), seats: next }); };
  const addSeat = (value: string | null) => {
    if (value === null) return;
    const known = seats.findIndex((each) => choiceOfSeat(each.seat) === value);
    setSeats(known === -1 ? [...seats, { count: 1, seat: seatOfChoice(value) }] : seats.map((each, index) => (index === known ? { ...each, count: each.count + 1 } : each)));
  };
  const buildersSay = () => {
    if (builders === null) return t("team.helpers.says.contract");
    return builders.atOnce === 0 ? t("team.helpers.says.none") : t("team.helpers.says.some", { number: builders.atOnce });
  };
  const coordinatorValue = choiceOfSeat(coordinator);
  const coordinatorData = coordinatorValue === null || coordinatorChoices.some((choice) => choice.value === coordinatorValue) ? [...coordinatorChoices] : [{ value: coordinatorValue, label: coordinatorValue }, ...coordinatorChoices];
  return (
    <Stack gap="md" data-testid="team-settings">
      <SettingRow label={t("team.main.label")} choice={{ value: coordinator, source: coordinator === null ? BUILT_IN : FROM_PLAN }} says={coordinator === null ? t("team.main.says.none") : t("team.main.says.some", { agent: nameOf(coordinator) })}>
        <Select
          aria-label={t("team.main.label")}
          size="xs"
          w={280}
          data={coordinatorData}
          value={coordinatorValue}
          placeholder={t("team.main.none")}
          onChange={(value) => { saving.send({ projectId, planKey, coordinator: value === null ? null : seatOfChoice(value) }); }}
          clearable
          searchable
          disabled={saving.pending}
        />
        <ModelFlag seat={coordinator} />
      </SettingRow>
      <SettingRow label={t("team.helpers.label")} choice={{ value: builders, source: builders === null ? BUILT_IN : FROM_PLAN }} says={buildersSay()}>
        <Select
          aria-label={t("team.helpers.label")}
          size="xs"
          w={280}
          data={[{ value: HELP.none, label: t("team.helpers.none") }, { value: HELP.some, label: t("team.helpers.some") }]}
          value={helpChosen(builders)}
          placeholder={t("team.helpers.contract")}
          onChange={(value) => { setBuilders(value === null ? null : { atOnce: value === HELP.none ? 0 : Math.max(builders?.atOnce ?? 0, FIRST_BUILDERS), seats: value === HELP.none ? [] : seats }); }}
          clearable
          disabled={saving.pending}
        />
        {builders !== null && builders.atOnce > 0 && <Count label={t("team.helpers.count")} value={builders.atOnce} unit={t("team.helpers.atOnce")} onSave={(atOnce) => { setBuilders({ ...builders, atOnce }); }} />}
      </SettingRow>
      {builders !== null && builders.atOnce > 0 && (
        <Stack gap="xs" data-testid="builder-seats">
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
          <Select aria-label={t("team.models.add")} placeholder={t("team.models.add")} size="xs" w={280} data={[...builderChoices]} value={null} onChange={addSeat} searchable disabled={saving.pending} />
          <Text size="xs" c="dimmed">
            {seats.length === 0 ? t("team.models.any") : t("team.models.named")}
          </Text>
        </Stack>
      )}
      {saving.problem !== null && <StateView state={{ kind: "failed", message: saving.problem }} />}
    </Stack>
  );
};
