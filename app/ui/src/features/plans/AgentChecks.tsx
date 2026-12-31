import { placeOf } from "@shared/agents/use-host-name";
import type { AgentInfo } from "@contracts/agents";
import type { Plan, PlanAgent, Seat } from "@contracts/plans";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack } from "@mantine/core";
import { TryAgent } from "@shared/agents/TryAgent";
import { TRY_AGENT } from "@shared/agents/try-agent";
import { AGENT_STANDINGS, standingOf, useAgents, useAgentTitle } from "@shared/agents/use-agents";
import { AsksFirst } from "@shared/agents/AsksFirst";
import { useFailureText } from "@shared/api/failure";
import { reportError } from "@shared/api/report-error";
import { useCatalog, clickCall } from "@shared/catalog/context";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";
import { StateView } from "@shared/ui/StateView";
import { useMutation } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { choiceOfSeat } from "@shared/agents/seat-choice";
import { usePlanWork } from "./api";
import { usePlanInHand } from "./assignments/context";
import { seatOfAgent } from "@shared/team/use-words";

/** Every agent of a plan's shift, on each of its connections, each with the first seat that names it, as they would work in the end. */
const seatsOf = (agents: readonly PlanAgent[]): readonly Seat[] =>
  [...new Map(agents.flatMap((agent) => { const seat = seatOfAgent(agent); return seat === null ? [] : [[placeOf(seat), seat] as const]; }).reverse()).values()].reverse();

/** Every agent a plan names, with the settings file that has it ask before each command, and whether there is something to say about it. */
export const useAgentChecks = (projectId: string, plan: Plan): readonly { readonly agent: AgentInfo; readonly seat: Seat; readonly asksIn: string | null; readonly unsure: boolean }[] => {
  const { agents } = useAgents();
  const named = usePlanInHand().agents ?? [];
  const asking = usePlanWork(projectId, plan.key).data?.work.asksFirst ?? [];
  return seatsOf(named).flatMap((seat) => {
    const agent = agents.find((each) => each.host === seat.host);
    return agent === undefined ? [] : [{ agent, seat, asksIn: asking.find((each) => each.host === seat.host)?.file ?? null, unsure: standingOf(agent) !== AGENT_STANDINGS.ready || agent.lastTry !== null }];
  });
};

/**
 * Whether each agent a plan names can work, before its shift needs it. One whose sign-in cannot be
 * read is said so, with the one tiny request that finds out; nothing is sent until it is clicked.
 */
export const AgentChecks = ({ projectId, plan, all = false }: Readonly<{ projectId: string; plan: Plan; /** Also offer to try every agent, the ones that look ready too. */ all?: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const catalog = useCatalog();
  const checks = useAgentChecks(projectId, plan);
  const shown = checks.filter(({ unsure }) => unsure);
  const asking = checks.flatMap(({ agent, asksIn }) => (asksIn === null ? [] : [{ host: agent.host, file: asksIn }]));
  const triable = checks.filter(({ agent }) => agent.triable && agent.installed);
  const title = useAgentTitle();
  const problemOf = useReceiptProblem();
  const failureText = useFailureText();
  /** Tries one agent: why it was not tried, in words, or null once it was. */
  const tryOne = async (seat: Seat): Promise<string | null> => {
    try {
      const receipt = await catalog.execute(clickCall(TRY_AGENT, { seat: choiceOfSeat(seat) ?? seat.host }));
      return receipt.status === RECEIPT_STATUSES.executed ? null : `${title(seat.host)}: ${problemOf(receipt)}`;
    } catch (error) {
      reportError(error, TRY_AGENT);
      return `${title(seat.host)}: ${failureText(error)}`;
    }
  };
  const tryAll = useMutation({ mutationFn: () => Promise.all(triable.map(({ seat }) => tryOne(seat))) });
  const untried = (tryAll.data ?? []).filter((problem) => problem !== null);
  if (shown.length === 0 && asking.length === 0 && !(all && triable.length > 0)) return null;
  return (
    <Stack gap="xs" data-testid="agent-checks">
      {shown.map(({ agent, seat }) => <TryAgent key={placeOf(seat)} agent={agent} seat={seat} />)}
      {asking.map(({ host, file }) => <AsksFirst key={host} host={host} file={file} />)}
      {all && triable.length > 0 && (
        <Group>
          <Button size="compact-xs" variant="subtle" loading={tryAll.isPending} onClick={() => { tryAll.mutate(); }}>
            {t("try.all")}
          </Button>
        </Group>
      )}
      {untried.map((problem) => <StateView key={problem} state={{ kind: "failed", message: problem }} />)}
    </Stack>
  );
};
