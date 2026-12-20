import type { AgentInfo } from "@contracts/agents";
import type { Plan, Seat } from "@contracts/plans";
import { ITEM_STATES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack } from "@mantine/core";
import { TryAgent } from "@shared/agents/TryAgent";
import { TRY_AGENT } from "@shared/agents/try-agent";
import { AGENT_STANDINGS, standingOf, useAgents } from "@shared/agents/use-agents";
import { AsksFirst } from "@shared/agents/AsksFirst";
import { useCatalog, clickCall } from "@shared/catalog/context";
import { useMutation } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { choiceOfSeat, usePlanWork } from "./api";

/** Every agent a plan's run would use, each with the first seat that names it. */
const seatsOf = (plan: Plan): readonly Seat[] => {
  const named = [
    plan.team.coordinator,
    ...(plan.team.builders?.seats ?? []).map(({ seat }) => seat),
    ...plan.items
      .filter((item) => item.state === ITEM_STATES.open)
      .flatMap((item) => {
        const review = item.review ?? plan.roles.review;
        return [item.builder ?? plan.roles.builder, review === "none" ? null : review, ...(item.fallback.length > 0 ? item.fallback : plan.roles.fallback)];
      }),
  ];
  return [...new Map(named.flatMap((seat) => (seat === null ? [] : [[seat.host, seat] as const])).reverse()).values()].reverse();
};

/** Every agent a plan names, with the settings file that has it ask before each command, and whether there is something to say about it. */
export const useAgentChecks = (projectId: string, plan: Plan): readonly { readonly agent: AgentInfo; readonly seat: Seat; readonly asksIn: string | null; readonly unsure: boolean }[] => {
  const { agents } = useAgents();
  const asking = usePlanWork(projectId, plan.key).data?.work.asksFirst ?? [];
  return seatsOf(plan).flatMap((seat) => {
    const agent = agents.find((each) => each.host === seat.host);
    return agent === undefined ? [] : [{ agent, seat, asksIn: asking.find((each) => each.host === seat.host)?.file ?? null, unsure: standingOf(agent) !== AGENT_STANDINGS.ready || agent.lastTry !== null }];
  });
};

/**
 * Whether each agent a plan names can work, before its run needs it. One whose sign-in cannot be
 * read is said so, with the one tiny request that finds out; nothing is sent until it is clicked.
 */
export const AgentChecks = ({ projectId, plan, all = false }: Readonly<{ projectId: string; plan: Plan; /** Also offer to try every agent, the ones that look ready too. */ all?: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const catalog = useCatalog();
  const checks = useAgentChecks(projectId, plan);
  const shown = checks.filter(({ unsure }) => unsure);
  const asking = checks.flatMap(({ agent, asksIn }) => (asksIn === null ? [] : [{ host: agent.host, file: asksIn }]));
  const triable = checks.filter(({ agent }) => agent.triable && agent.installed);
  const tryAll = useMutation({ mutationFn: () => Promise.all(triable.map(({ seat }) => catalog.execute(clickCall(TRY_AGENT, { seat: choiceOfSeat(seat) ?? seat.host })))) });
  if (shown.length === 0 && asking.length === 0 && !(all && triable.length > 0)) return null;
  return (
    <Stack gap="xs" data-testid="agent-checks">
      {shown.map(({ agent, seat }) => <TryAgent key={agent.host} agent={agent} seat={seat} />)}
      {asking.map(({ host, file }) => <AsksFirst key={host} host={host} file={file} />)}
      {all && triable.length > 0 && (
        <Group>
          <Button size="compact-xs" variant="subtle" loading={tryAll.isPending} onClick={() => { tryAll.mutate(); }}>
            {t("try.all")}
          </Button>
        </Group>
      )}
    </Stack>
  );
};
