import { seatOf, seatText } from "@contracts/agents";
import type { Plan, PlanShift } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Collapse, Group, Select, Stack, Text } from "@mantine/core";
import { useSeatName } from "@shared/agents/use-seat-name";
import { Dialog } from "@shared/ui/Dialog";
import { reportUnexplained, useFailureText } from "@shared/api/failure";
import { useShiftLines } from "@shared/records/shift-lines";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { choiceOfSeat, leavePlanRoom, startSeatOfChoice, usePlanAgents, useStartOptions } from "./api";
import { AgentChecks } from "./AgentChecks";
import { BRANCH_CHOICES, BranchChoice, branchArguments, FIRST_BRANCH, useBranchProblemWords } from "./BranchChoice";
import { assignedInAll } from "./assignments/AssignedAgents";
import { PlanInHandProvider, usePlanInHand } from "./assignments/context";
import { PlanProblems, type ProblemPlace } from "./assignments/PlanProblems";
import { Roster } from "./assignments/Roster";
import { HooksMissing } from "./HooksMissing";
import { ShiftSettings } from "./ShiftSettings";

/** The choice that starts a plan on the project's own rules, with no member settings. */
const NO_SETTINGS = "";

/** One part of the start on a line: what holds now, and on demand the fields that change it. A part with a problem stays open. */
const Fold = ({ label, says, problem = false, children }: Readonly<{ label: string; says: ReactNode; problem?: boolean; children: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const [opened, setOpened] = useState(false);
  const shown = opened || problem;
  const press = shown ? tCommon("actions.close") : t("changeRoles");
  return (
    <Stack gap="xs" data-testid="start-part">
      <Group justify="space-between" wrap="nowrap" align="flex-start" gap="sm">
        <Stack gap={2} miw={0}>
          <Text size="sm" fw={500}>
            {label}
          </Text>
          {!shown && (
            <Text size="xs" c="dimmed" component="div">
              {says}
            </Text>
          )}
        </Stack>
        <Button size="compact-xs" variant="subtle" style={{ flex: "none" }} aria-expanded={shown} aria-label={`${press}: ${label}`} onClick={() => { setOpened(!shown); }}>
          {press}
        </Button>
      </Group>
      <Collapse expanded={shown}>{children}</Collapse>
    </Stack>
  );
};

/** What the shift will do about its checks, its questions and its length, a sentence each. */
const HowItWorks = ({ shift }: Readonly<{ shift: PlanShift }>) => {
  const lines = useShiftLines();
  return [lines.checks(shift.checks.value), lines.questions(shift.questions.value), lines.hours(shift.hours.value)].map((line) => <div key={line}>{line}</div>);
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
  const [leaving, setLeaving] = useState(false);
  const [leaveError, setLeaveError] = useState<string | null>(null);
  const failure = useFailureText();
  const nameOf = useSeatName(projectId);
  const data = options.data;
  const projectSeat = data === undefined || choiceOfSeat(data.coordinator) === null ? null : seatText(data.coordinator);
  const namedSeat = planSeat ?? projectSeat;
  // The seat the start is asked to run on, when it is not the one it has anyway.
  const asked = seat === null || seat === namedSeat ? null : seat;
  const inHand = usePlanInHand();
  const working = usePlanAgents(projectId, plan.key, asked === null ? null : startSeatOfChoice(asked));
  const branchProblem = useBranchProblemWords(projectId, branch, data);
  // Leaving the room is the person's own step, so it is a click here and never a catalog action an agent could call.
  const leave = () => {
    setLeaving(true);
    setLeaveError(null);
    leavePlanRoom(projectId)
      .then(() => options.refetch())
      .catch((cause: unknown) => {
        reportUnexplained(cause, "plan-room.leave");
        setLeaveError(failure(cause));
      })
      .finally(() => { setLeaving(false); });
  };
  // A project of files alone has no branch to name.
  const hasBranches = data !== undefined && (data.branch !== null || data.branches.length > 0 || plan.repositories.length > 0);
  const empty = plan.items.length === 0;
  const chosenSeat = seat ?? namedSeat;
  const named = namedSeat === null ? null : seatOf(namedSeat);
  const chosen = chosenSeat === null ? null : seatOf(chosenSeat);
  const hostHint = () => {
    if (planSeat !== null) return t("start.hostFromPlan");
    return t(projectSeat === null ? "start.hostHint" : "start.hostFromProject");
  };
  // Left as it is, the agent keeps its effort, which no picker value carries.
  const go = (trustFolder: boolean) => { onStart({ ...(hasBranches ? branchArguments(branch, data) : {}), settings, ...(asked === null ? {} : { seat: asked }), ...(trustFolder ? { trustFolder } : {}) }); };
  return (
    <Dialog opened={opened} onClose={onClose} title={t("start.label")} radius="lg">
      <QueryState isPending={options.isPending} error={options.error} hasData={data !== undefined} onRetry={() => void options.refetch()} failureMessage={t("start.optionsFailed")}>
        {data !== undefined && (
          <Stack gap="sm" data-testid="start-dialog">
            {/* Who runs it comes first: it is the one choice the start waits for. */}
            <Select
              label={t("start.host")}
              description={hostHint()}
              data={namedSeat === null || choices.some((choice) => choice.value === namedSeat) ? choices : [{ value: namedSeat, label: named === null ? namedSeat : nameOf(named) }, ...choices]}
              value={chosenSeat}
              onChange={setSeat}
              searchable
              comboboxProps={{ withinPortal: false }}
            />
            {chosen !== null && <HooksMissing host={chosen.host} />}
            <PlanInHandProvider value={{ ...inHand, agents: working.data?.agents }}>
              {assignedInAll(plan.assigned) > 1 && <Roster />}
              <PlanProblems misread={working.data?.misread ?? []} onPick={onPick} />
            </PlanInHandProvider>
            {working.error !== null && <StateView state={{ kind: "failed", message: t("agents.unreadable"), onRetry: () => void working.refetch() }} />}
            <AgentChecks projectId={projectId} plan={plan} all />
            {hasBranches && (
              <Fold label={t("start.branch.label")} says={branch.choice === BRANCH_CHOICES.name ? <bdi>{branch.name ?? data.branch}</bdi> : [t("start.branch.agent"), branch.instruction.trim()].filter((part) => part !== "").join(": ")} problem={branchProblem !== null}>
                <BranchChoice options={data} draft={branch} problem={branchProblem} onChange={setBranch} />
              </Fold>
            )}
            {(plan.shift !== null || data.settings.length > 0) && (
              <Fold label={t("shift.label")} says={<>{settings !== NO_SETTINGS && <div>{`${t("start.settings")}: ${settings}`}</div>}{plan.shift !== null && <HowItWorks shift={plan.shift} />}</>}>
                <Stack gap="md">
                  {data.settings.length > 0 && (
                    <Select
                      label={t("start.settings")}
                      data={[{ value: NO_SETTINGS, label: t("start.noSettings") }, ...data.settings.map((name) => ({ value: name, label: name }))]}
                      value={settings}
                      onChange={(value) => { setSettings(value ?? NO_SETTINGS); }}
                      allowDeselect={false}
                      comboboxProps={{ withinPortal: false }}
                    />
                  )}
                  {plan.shift !== null && <ShiftSettings projectId={projectId} planKey={plan.key} shift={plan.shift} />}
                </Stack>
              </Fold>
            )}
            {empty && <Text size="sm" c="orange">{t("start.noItems")}</Text>}
            {data.planRoomOpen && (
              <Alert color="yellow" variant="light" title={t("start.planRoomTitle")}>
                <Stack gap="xs" align="flex-start">
                  <Text size="sm">{t("start.planRoom")}</Text>
                  <Button size="xs" variant="light" color="yellow" loading={leaving} onClick={leave}>
                    {t("start.leavePlanRoom")}
                  </Button>
                  {leaveError !== null && <StateView state={{ kind: "failed", message: leaveError }} />}
                </Stack>
              </Alert>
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
            {error !== null && !untrusted && <StateView state={{ kind: "failed", message: error }} />}
            <Button fullWidth loading={busy} disabled={empty || data.planRoomOpen || chosenSeat === null || branchProblem !== null} onClick={() => { go(false); }}>
              {t("start.go")}
            </Button>
          </Stack>
        )}
      </QueryState>
    </Dialog>
  );
};
