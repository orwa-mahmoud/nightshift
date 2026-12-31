import { seatOf, seatText } from "@contracts/agents";
import type { Plan, PlanShift, ShiftChecks } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Select, Stack, Text } from "@mantine/core";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { useSeatName } from "@shared/agents/use-seat-name";
import { withSaved } from "@shared/ui/choices";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { useShiftLines } from "@shared/records/shift-lines";
import { PermissionsNote } from "@shared/settings/PermissionsNote";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { choiceOfSeat, startSeatOfChoice } from "@shared/agents/seat-choice";
import { usePlanAgents, useStartOptions } from "./api";
import { AgentChecks } from "./AgentChecks";
import { BranchChoice, branchArguments, branchNamed, FIRST_BRANCH, useBranchProblemWords } from "./BranchChoice";
import { assignedInAll } from "./assignments/AssignedAgents";
import { PlanInHandProvider, usePlanInHand } from "./assignments/context";
import { PlanProblems, type ProblemPlace } from "./assignments/PlanProblems";
import { Roster } from "./assignments/Roster";
import { SeatSelect } from "@shared/team/SeatPick";
import { startSeatHint } from "./assignments/start-seat";
import { Fold } from "./Fold";
import { HooksMissing } from "./HooksMissing";
import { ShiftSettings } from "./ShiftSettings";
import { NO_PROFILE, StartProfile, useProfileChecks } from "./StartProfile";

/** The choice that starts a plan on the project's own rules, with no member settings. */
const NO_SETTINGS = "";

/** What the shift will do about its checks, its questions and its length, a sentence each. */
const HowItWorks = ({ shift, checks }: Readonly<{ shift: PlanShift; checks: ShiftChecks | null }>) => {
  const lines = useShiftLines();
  return [lines.checks(checks), lines.questions(shift.questions.value), lines.hours(shift.hours.value)].map((line) => <div key={line}>{line}</div>);
};

/**
 * Start asks only what it waits for: the agent the shift starts on. The branch and how the shift will
 * work stand under it as they are, each opened by the person who wants it otherwise: a branch the
 * agent names, the project's own rules, and what the plan says. Who works the shift and what stands
 * in its way can be read before it starts. The agent the shift starts on is
 * the one the plan names, else the project's coordinator default, and the person may change it; a
 * project with neither picks it here. An agent that does not run Nightshift's hooks is warned about.
 */
export const StartDialog = ({ projectId, plan, opened, onClose, planSeat, onPick, choices, onStart, busy, error, untrusted }: Readonly<{
  projectId: string;
  plan: Plan;
  opened: boolean;
  onClose: () => void;
  /** The coordinator the plan's own Worker line names, as a picker value. */
  planSeat: string | null;
  /** Opens the fields of a line, on the plan behind this window. */
  onPick: (place: ProblemPlace) => void;
  choices: { value: string; label: string }[];
  onStart: (args: Record<string, unknown>) => void;
  /** A start is under way. */
  busy: boolean;
  error: string | null;
  /** The agent asks whether the person trusts the project's folder before it works there. */
  untrusted: boolean;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const options = useStartOptions(projectId, plan.key, opened);
  const [branch, setBranch] = useState(FIRST_BRANCH);
  const [settings, setSettings] = useState<string>(NO_SETTINGS);
  const [seat, setSeat] = useState<string | null>(null);
  const [profile, setProfile] = useState<string | null>(null);
  const nameOf = useSeatName(projectId);
  const data = options.data;
  const projectSeat = data === undefined || choiceOfSeat(data.coordinator) === null ? null : seatText(data.coordinator);
  const namedSeat = planSeat ?? projectSeat;
  // The seat the start is asked to run on, when it is not the one it has anyway.
  const asked = seat === null || seat === namedSeat ? null : seat;
  const inHand = usePlanInHand();
  const working = usePlanAgents(projectId, plan.key, asked === null ? null : startSeatOfChoice(asked));
  const branchName = data === undefined ? null : branchNamed(branch, data);
  const branchProblem = useBranchProblemWords(projectId, branch, data);
  // A project of files alone has no branch to name.
  const hasBranches = data !== undefined && (data.branch !== null || data.branches.length > 0 || plan.repositories.length > 0);
  const empty = plan.items.length === 0;
  // A catalog with no profile leaves nothing to ask.
  const asksProfile = data !== undefined && data.asksProfile && data.profiles.length > 0;
  const checksOfProfile = useProfileChecks(projectId, plan, profile);
  const chosenSeat = seat ?? namedSeat;
  const chosen = chosenSeat === null ? null : seatOf(chosenSeat);
  // Left as it is, the agent keeps its effort, which no picker value carries.
  const go = (trustFolder: boolean) => { onStart({ ...(hasBranches ? branchArguments(branch, data) : {}), settings, ...(asked === null ? {} : { seat: asked }), ...(profile === null || profile === NO_PROFILE ? {} : { profile }), ...(trustFolder ? { trustFolder } : {}) }); };
  return (
    <Dialog opened={opened} onClose={onClose} title={t("start.label")} radius="lg" size="lg">
      <QueryState isPending={options.isPending} error={options.error} hasData={data !== undefined} onRetry={() => void options.refetch()} failureMessage={t("start.optionsFailed")}>
        {data !== undefined && (
          <Stack gap="sm" data-testid="start-dialog">
            {/* Who runs it comes first: it is the one choice the start waits for. */}
            <Stack gap={4}>
              <SeatSelect
                label={t("start.host")}
                description={t(startSeatHint(planSeat, projectSeat))}
                choices={choices}
                lines={withSaved(choices, [namedSeat], (value) => nameOf(startSeatOfChoice(value)))}
                value={chosenSeat}
                onChange={setSeat}
              />
              <ModelFlag seat={chosen} />
            </Stack>
            {chosen !== null && <HooksMissing host={chosen.host} connection={chosen.connection} />}
            <PlanInHandProvider value={{ ...inHand, agents: working.data?.agents }}>
              {assignedInAll(plan.assigned) > 1 && <Roster />}
              <PlanProblems misread={working.data?.misread ?? []} onPick={onPick} />
            </PlanInHandProvider>
            {working.error !== null && <StateView state={{ kind: "failed", message: t("agents.unreadable"), onRetry: () => void working.refetch() }} />}
            <AgentChecks projectId={projectId} plan={plan} all />
            {asksProfile && <StartProfile projectId={projectId} planKey={plan.key} options={data} value={profile} onChange={setProfile} />}
            {hasBranches && (
              <Fold label={t("start.branch.label")} says={branchName === null ? [t("start.branch.agent"), branch.instruction.trim()].filter((part) => part !== "").join(": ") : <bdi>{branchName}</bdi>} problem={branchProblem !== null}>
                <BranchChoice options={data} draft={branch} problem={branchProblem} onChange={setBranch} />
              </Fold>
            )}
            {(plan.shift !== null || data.settings.length > 0) && (
              <Fold label={t("shift.label")} says={<>{settings !== NO_SETTINGS && <div>{`${t("start.settings")}: ${settings}`}</div>}{plan.shift !== null && <HowItWorks shift={plan.shift} checks={checksOfProfile ?? plan.shift.checks.value} />}</>}>
                <Stack gap="md">
                  {data.settings.length > 0 && (
                    <Select
                      label={t("start.settings")}
                      data={[{ value: NO_SETTINGS, label: t("start.noSettings") }, ...data.settings.map((name) => ({ value: name, label: name }))]}
                      value={settings}
                      onChange={(value) => { setSettings(value ?? NO_SETTINGS); }}
                      allowDeselect={false}
                    />
                  )}
                  {plan.shift !== null && <ShiftSettings projectId={projectId} planKey={plan.key} shift={plan.shift} />}
                </Stack>
              </Fold>
            )}
            <PermissionsNote projectId={projectId} place={{ kind: "plan", planKey: plan.key }} asked={{ settings, ...(profile === null ? {} : { profile }) }} asksProfile={asksProfile} />
            {data.changed.length > 0 && (
              <Text size="sm" c="dimmed" data-testid="start-changed">
                {t("start.changed")} <bdi>{data.changed.join(", ")}</bdi>
              </Text>
            )}
            {untrusted && (
              <Alert color="yellow" variant="light" title={t("start.trustTitle")}>
                <Stack gap="xs" align="flex-start">
                  <Text size="sm">{t("start.trust")}</Text>
                  <Button size="xs" variant="light" color="yellow" loading={busy} onClick={() => { go(true); }}>
                    {t("start.trustAndStart")}
                  </Button>
                </Stack>
              </Alert>
            )}
            <DialogFooter
              note={
                <>
                  {empty && <Text size="sm" c="orange">{t("start.noItems")}</Text>}
                  {error !== null && !untrusted && <StateView state={{ kind: "failed", message: error }} />}
                </>
              }
            >
              <Button fullWidth loading={busy} disabled={empty || chosenSeat === null || (asksProfile && profile === null) || branchProblem !== null} onClick={() => { go(false); }}>
                {t("start.go")}
              </Button>
            </DialogFooter>
          </Stack>
        )}
      </QueryState>
    </Dialog>
  );
};
