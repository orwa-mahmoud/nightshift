import type { PlanBuilders } from "@contracts/plans";
import { COMMIT_POLICIES, PLAN_PLACES, SHIFT_CHOICE_SOURCES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Select, Stack, Text } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useListFocus } from "@shared/hooks/use-list-focus";
import { StateView } from "@shared/ui/StateView";
import { useClearButton } from "@shared/ui/use-clear-button";
import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "./action-keys";
import { AddAgent } from "./assignments/AddAgent";
import { AssignmentRow } from "./assignments/AssignmentRow";
import { usePlanInHand } from "./assignments/context";
import { Fallbacks, numbered } from "./assignments/Fallbacks";
import { Reviewers } from "./assignments/Reviewers";
import { useLine } from "./assignments/use-line";
import { useTakeOut } from "./assignments/use-take-out";
import { Count, SettingRow } from "./SettingRow";
import { TEAM_PARTS, type TeamAsk, type TeamPart } from "./team-parts";

const [FROM_PLAN, , BUILT_IN] = SHIFT_CHOICE_SOURCES;
/** What the Coordinator does beside its Builders. */
const DIRECTS = { both: "both", only: "only" } as const;
const HELP = { none: "none", some: "some" } as const;
/** What a plan starts at when it first asks for Builders. */
const FIRST_BUILDERS = 2;

/** Whether a plan asks for Builders, as the picker says it; null while it leaves that to its contract. */
const helpChosen = (builders: PlanBuilders | null): (typeof HELP)[keyof typeof HELP] | null => {
  if (builders === null) return null;
  return builders.atOnce === 0 ? HELP.none : HELP.some;
};

/**
 * Who works the plan's shift: the Coordinator, how many Builders may work at once and who they
 * are, and who builds, reviews and takes over every item that names nobody. Each is written on
 * the plan as it is chosen.
 */
export const TeamSettings = ({ asked }: Readonly<{ /** The part a click elsewhere asked to see. */ asked: TeamAsk | null }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan, choices } = usePlanInHand();
  const atOnce = useActionClick(PLAN_ACTIONS.atOnce);
  const counting = useActionClick(PLAN_ACTIONS.agent);
  const committing = useActionClick(PLAN_ACTIONS.commits);
  const directing = useActionClick(PLAN_ACTIONS.team);
  const { write, pending, problem } = useLine(projectId, plan);
  const { list, askFocus } = useListFocus(pending);
  const clearBuilders = useClearButton({ "aria-label": t("team.builders.label") });
  const { builders } = plan.team;
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (asked === null) return;
    const part = root.current?.querySelector<HTMLElement>(`[data-part="${asked.part}"]`);
    part?.scrollIntoView({ block: "center" });
    part?.focus({ preventScroll: true });
  }, [asked]);
  const askOf = (part: TeamPart) => (asked?.part === part ? { openAsk: asked.ask } : {});
  const help = helpChosen(builders);
  /** What the field shows: what the plan says, also after a choice that was let go or not written. */
  const helpWords = help === null ? "" : t(`team.builders.${help}`);
  const seats = builders?.seats ?? [];
  const { askFirst, question } = useTakeOut(projectId);
  const setAtOnce = (next: number | null) => { atOnce.send({ projectId, planKey: plan.key, atOnce: next }); };
  const pickHelp = (picked: string | null) => {
    if (picked === HELP.some) {
      setAtOnce(Math.max(builders?.atOnce ?? 0, FIRST_BUILDERS));
      return;
    }
    // A plan that asks for no Builders, or leaves them to its contract, names none.
    const named = numbered(seats.map(({ seat }) => seat)).flatMap(({ said, entry }) => (said === null ? [] : [{ line: { place: PLAN_PLACES.anyBuilder, entry }, said }]));
    askFirst(named, () => { setAtOnce(picked === HELP.none ? 0 : null); });
  };
  const { commits, onlyDirects } = plan.team;
  // Whose commits they are is a question only once there are Builders, or someone answered it.
  const commitsMatter = (builders !== null && builders.atOnce > 0) || commits.source !== BUILT_IN;
  const buildersSay = () => {
    if (builders === null) return t("team.builders.says.contract");
    return builders.atOnce === 0 ? t("team.builders.says.none") : t("team.builders.says.some", { number: builders.atOnce });
  };
  const busy = atOnce.pending || counting.pending || pending;
  const failed = atOnce.problem ?? counting.problem ?? committing.problem ?? directing.problem ?? problem;
  return (
    <Stack gap="md" ref={root} data-testid="team-settings">
      <Stack gap={4} tabIndex={-1} data-part={TEAM_PARTS.coordinator}>
        <AssignmentRow line={{ place: PLAN_PLACES.coordinator }} {...askOf(TEAM_PARTS.coordinator)} />
        <Text size="xs" c="dimmed">{t(plan.team.coordinator === null ? "team.main.says.none" : "team.main.says.some")}</Text>
      </Stack>
      <div tabIndex={-1} data-part={TEAM_PARTS.builders}>
        <SettingRow label={t("team.builders.label")} choice={{ value: builders, source: builders === null ? BUILT_IN : FROM_PLAN }} says={buildersSay()}>
          <Select
            aria-label={t("team.builders.label")}
            size="xs"
            w={280}
            data={[{ value: HELP.none, label: t("team.builders.none") }, { value: HELP.some, label: t("team.builders.some") }]}
            value={help}
            searchValue={helpWords}
            placeholder={t("team.builders.contract")}
            onChange={pickHelp}
            clearable
            clearButtonProps={clearBuilders}
            allowDeselect={false}
            disabled={busy}
          />
          {builders !== null && builders.atOnce > 0 && <Count label={t("team.builders.count")} value={builders.atOnce} unit={t("team.builders.atOnce")} saving={busy} onSave={setAtOnce} />}
        </SettingRow>
      </div>
      {builders !== null && builders.atOnce > 0 && (
        <Stack gap="xs" ref={list} tabIndex={-1} role="group" aria-label={t("team.models.label")} data-testid="builder-seats">
          <Text size="sm" fw={500}>{t("team.models.label")}</Text>
          {numbered(seats.map(({ seat }) => seat)).map(({ key, entry }) => {
            const line = { place: PLAN_PLACES.anyBuilder, entry } as const;
            const count = seats[entry - 1]?.count ?? 1;
            return (
              <AssignmentRow key={key} line={line} onRemove={() => { askFocus(); write(line, null); }}>
                <Count
                  label={t("team.models.count", { number: entry })}
                  value={count}
                  unit="×"
                  saving={busy}
                  onSave={(next) => { const said = seats[entry - 1]?.seat ?? null; counting.send({ projectId, planKey: plan.key, at: line.place, entry, was: said, to: said, count: next }); }}
                />
              </AssignmentRow>
            );
          })}
          <AddAgent label={t("team.models.add")} choices={choices.builder} disabled={busy} onAdd={(seat) => { write({ place: PLAN_PLACES.anyBuilder, entry: seats.length + 1 }, seat); }} />
          <Text size="xs" c="dimmed">{seats.length === 0 ? t("team.models.any") : t("team.models.named")}</Text>
        </Stack>
      )}
      {((builders !== null && builders.atOnce > 0) || onlyDirects) && (
        <SettingRow label={t("team.directs.label")} choice={{ value: onlyDirects, source: onlyDirects ? FROM_PLAN : BUILT_IN }} says={t(`team.directs.says.${onlyDirects ? "only" : "both"}`)}>
          <Select aria-label={t("team.directs.label")} size="xs" w={280} data={Object.values(DIRECTS).map((way) => ({ value: way, label: t(`team.directs.${way}`) }))} value={onlyDirects ? DIRECTS.only : DIRECTS.both} onChange={(way) => { directing.send({ projectId, planKey: plan.key, onlyDirects: way === DIRECTS.only }); }} allowDeselect={false} disabled={directing.pending} />
        </SettingRow>
      )}
      {commitsMatter && <SettingRow label={t("team.commits.label")} choice={commits} says={t(`team.commits.says.${commits.value}`)}>
        <Select aria-label={t("team.commits.label")} size="xs" w={280} data={Object.values(COMMIT_POLICIES).map((who) => ({ value: who, label: t(`team.commits.${who}`) }))} value={commits.value} onChange={(value) => { const who = Object.values(COMMIT_POLICIES).find((each) => each === value); if (who !== undefined) committing.send({ projectId, planKey: plan.key, commits: who }); }} allowDeselect={false} disabled={committing.pending} />
      </SettingRow>}
      <Stack gap="xs" data-testid="plan-roles">
        <Text size="sm" fw={500}>{t("team.every.label")}</Text>
        <Text size="xs" c="dimmed">{t("team.every.hint")}</Text>
        <AssignmentRow line={{ place: PLAN_PLACES.builder, item: null }} />
        <Stack gap={4} tabIndex={-1} data-part={TEAM_PARTS.review}>
          <Reviewers item={null} {...askOf(TEAM_PARTS.review)} />
          <Text size="xs" c="dimmed">{t("team.review.says")}</Text>
        </Stack>
        <Text size="sm" c="dimmed">{t("fallback")}</Text>
        <Fallbacks item={null} entries={plan.roles.fallback} />
      </Stack>
      {failed !== null && <StateView state={{ kind: "failed", message: failed }} />}
      {question}
    </Stack>
  );
};
