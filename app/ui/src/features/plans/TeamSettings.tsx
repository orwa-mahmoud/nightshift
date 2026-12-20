import type { PlanBuilders } from "@contracts/plans";
import { PLAN_PLACES, SHIFT_CHOICE_SOURCES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Select, Stack, Text } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "./action-keys";
import { AddAgent } from "./assignments/AddAgent";
import { AssignmentRow } from "./assignments/AssignmentRow";
import { usePlanInHand } from "./assignments/context";
import { Fallbacks, numbered } from "./assignments/Fallbacks";
import { useLine } from "./assignments/use-line";
import { Count, SettingRow } from "./SettingRow";

const [FROM_PLAN, , BUILT_IN] = SHIFT_CHOICE_SOURCES;
const HELP = { none: "none", some: "some" } as const;
/** What a plan starts at when it first asks for Builders. */
const FIRST_BUILDERS = 2;

/** Whether a plan asks for Builders, as the picker says it; null while it leaves that to its contract. */
const helpChosen = (builders: PlanBuilders | null): string | null => {
  if (builders === null) return null;
  return builders.atOnce === 0 ? HELP.none : HELP.some;
};

/**
 * Who works the plan's shift: the Coordinator, how many Builders may work at once and who they
 * are, and who builds, reviews and takes over every item that names nobody. Each is written on
 * the plan as it is chosen.
 */
export const TeamSettings = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan, choices } = usePlanInHand();
  const saving = useActionClick(PLAN_ACTIONS.team);
  const { write, pending, problem } = useLine(projectId, plan);
  const { builders } = plan.team;
  const seats = builders?.seats ?? [];
  const setBuilders = (next: PlanBuilders | null) => { saving.send({ projectId, planKey: plan.key, builders: next }); };
  const inAll = (counts: readonly number[]): number => counts.reduce((sum, count) => sum + count, 0);
  const buildersSay = () => {
    if (builders === null) return t("team.builders.says.contract");
    return builders.atOnce === 0 ? t("team.builders.says.none") : t("team.builders.says.some", { number: builders.atOnce });
  };
  const busy = saving.pending || pending;
  const failed = saving.problem ?? problem;
  return (
    <Stack gap="md" data-testid="team-settings">
      <Stack gap={4}>
        <AssignmentRow line={{ place: PLAN_PLACES.coordinator }} />
        <Text size="xs" c="dimmed">{t(plan.team.coordinator === null ? "team.main.says.none" : "team.main.says.some")}</Text>
      </Stack>
      <SettingRow label={t("team.builders.label")} choice={{ value: builders, source: builders === null ? BUILT_IN : FROM_PLAN }} says={buildersSay()}>
        <Select
          aria-label={t("team.builders.label")}
          size="xs"
          w={280}
          data={[{ value: HELP.none, label: t("team.builders.none") }, { value: HELP.some, label: t("team.builders.some") }]}
          value={helpChosen(builders)}
          placeholder={t("team.builders.contract")}
          onChange={(value) => { setBuilders(value === null ? null : { atOnce: value === HELP.none ? 0 : Math.max(builders?.atOnce ?? 0, FIRST_BUILDERS), seats: value === HELP.none ? [] : seats }); }}
          clearable
          disabled={busy}
        />
        {builders !== null && builders.atOnce > 0 && <Count label={t("team.builders.count")} value={builders.atOnce} unit={t("team.builders.atOnce")} onSave={(atOnce) => { setBuilders({ ...builders, atOnce }); }} />}
      </SettingRow>
      {builders !== null && builders.atOnce > 0 && (
        <Stack gap="xs" data-testid="builder-seats">
          <Text size="sm" fw={500}>{t("team.models.label")}</Text>
          {numbered(seats.map(({ seat }) => seat)).map(({ key, entry }) => {
            const line = { place: PLAN_PLACES.anyBuilder, entry } as const;
            const count = seats[entry - 1]?.count ?? 1;
            return (
              <AssignmentRow key={key} line={line} onRemove={() => { write(line, null); }}>
                <Count
                  label={t("team.models.count", { number: entry })}
                  value={count}
                  unit="×"
                  onSave={(next) => {
                    const changed = seats.map((each, at) => (at === entry - 1 ? { ...each, count: next } : each));
                    setBuilders({ atOnce: inAll(changed.map((each) => each.count)), seats: changed });
                  }}
                />
              </AssignmentRow>
            );
          })}
          <AddAgent label={t("team.models.add")} choices={choices.builder} disabled={busy} onAdd={(seat) => { const all = [...seats, { count: 1, seat }]; setBuilders({ atOnce: inAll(all.map(({ count }) => count)), seats: all }); }} />
          <Text size="xs" c="dimmed">{seats.length === 0 ? t("team.models.any") : t("team.models.named")}</Text>
        </Stack>
      )}
      <Stack gap="xs" data-testid="plan-roles">
        <Text size="sm" fw={500}>{t("team.every.label")}</Text>
        <Text size="xs" c="dimmed">{t("team.every.hint")}</Text>
        <AssignmentRow line={{ place: PLAN_PLACES.builder, item: null }} />
        <AssignmentRow line={{ place: PLAN_PLACES.reviewer, item: null }} offersNobody />
        <Text size="sm" c="dimmed">{t("fallback")}</Text>
        <Fallbacks item={null} entries={plan.roles.fallback} />
      </Stack>
      {failed !== null && <StateView state={{ kind: "failed", message: failed }} />}
    </Stack>
  );
};
