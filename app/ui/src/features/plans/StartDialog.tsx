import { seatOf } from "@contracts/agents";
import type { Plan } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Select, Stack, Text } from "@mantine/core";
import { useSeatName } from "@shared/agents/use-seat-name";
import { Dialog } from "@shared/ui/Dialog";
import { reportUnexplained, useFailureText } from "@shared/api/failure";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { leavePlanRoom, startSeatOfChoice, usePlanAgents, useStartOptions } from "./api";
import { AgentChecks } from "./AgentChecks";
import { BranchChoice, branchArguments, FIRST_BRANCH, useBranchProblemWords } from "./BranchChoice";
import { PlanInHandProvider, usePlanInHand } from "./assignments/context";
import { PlanProblems, type ProblemPlace } from "./assignments/PlanProblems";
import { Roster } from "./assignments/Roster";
import { ShiftSettings } from "./ShiftSettings";

/** The choice that starts a plan on the project's own rules, with no member settings. */
const NO_SETTINGS = "";

/**
 * Start shows the branch, the settings and how the shift will work, each with today's choice already
 * in place: a branch the agent names, the project's own rules, and what the plan says. Who works the
 * shift and what stands in its way can be read before it starts. The agent the shift starts on is
 * the one the plan names, which the person may change; with none, a project with no coordinator
 * default picks it here.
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
  // The seat the start is asked to run on, when it is not the plan's own.
  const asked = seat === null || seat === planSeat ? null : seat;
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
  const needsSeat = planSeat === null && data?.coordinator.host === "";
  const chosenSeat = seat ?? planSeat;
  const planned = planSeat === null ? null : seatOf(planSeat);
  // Left as it is, the agent is the plan's own, whose effort no picker value carries.
  const go = (trustFolder: boolean) => { onStart({ ...(hasBranches ? branchArguments(branch, data) : {}), settings, ...(asked === null ? {} : { seat: asked }), ...(trustFolder ? { trustFolder } : {}) }); };
  return (
    <Dialog opened={opened} onClose={onClose} title={t("start.label")} radius="lg">
      <QueryState isPending={options.isPending} error={options.error} hasData={data !== undefined} onRetry={() => void options.refetch()} failureMessage={t("start.optionsFailed")}>
        {data !== undefined && (
          <Stack gap="sm" data-testid="start-dialog">
            {hasBranches && <BranchChoice options={data} draft={branch} problem={branchProblem} onChange={setBranch} />}
            <Select
              label={t("start.settings")}
              data={[{ value: NO_SETTINGS, label: t("start.noSettings") }, ...data.settings.map((name) => ({ value: name, label: name }))]}
              value={settings}
              onChange={(value) => { setSettings(value ?? NO_SETTINGS); }}
              allowDeselect={false}
              comboboxProps={{ withinPortal: false }}
            />
            {(needsSeat || planSeat !== null) && (
              <Select
                label={t("start.host")}
                description={planSeat === null ? t("start.hostHint") : t("start.hostFromPlan")}
                data={planSeat === null || choices.some((choice) => choice.value === planSeat) ? choices : [{ value: planSeat, label: planned === null ? planSeat : nameOf(planned) }, ...choices]}
                value={chosenSeat}
                onChange={setSeat}
                searchable
                comboboxProps={{ withinPortal: false }}
              />
            )}
            <PlanInHandProvider value={{ ...inHand, agents: working.data?.agents }}>
              <Roster />
              <PlanProblems misread={working.data?.misread ?? []} onPick={onPick} />
            </PlanInHandProvider>
            {working.error !== null && <StateView state={{ kind: "failed", message: t("agents.unreadable"), onRetry: () => void working.refetch() }} />}
            {plan.shift !== null && <ShiftSettings projectId={projectId} planKey={plan.key} shift={plan.shift} />}
            <AgentChecks projectId={projectId} plan={plan} all />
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
            <Button fullWidth loading={busy} disabled={data.planRoomOpen || (needsSeat && chosenSeat === null) || branchProblem !== null} onClick={() => { go(false); }}>
              {t("start.go")}
            </Button>
          </Stack>
        )}
      </QueryState>
    </Dialog>
  );
};
