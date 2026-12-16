import type { AgentInfo } from "@contracts/agents";
import type { Plan, Seat } from "@contracts/plans";
import { ITEM_STATES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack } from "@mantine/core";
import { TryAgent } from "@shared/agents/TryAgent";
import { TRY_AGENT } from "@shared/agents/try-agent";
import { AGENT_STANDINGS, standingOf, useAgents } from "@shared/agents/use-agents";
import { useCatalog, clickCall } from "@shared/catalog/context";
import { useMutation } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { choiceOfSeat } from "./api";

/** Every agent a plan's run would use, each with the first seat that names it. */
const seatsOf = (plan: Plan): readonly Seat[] => {
  const named = [
    plan.team.main,
    ...(plan.team.helpers?.seats ?? []).map(({ seat }) => seat),
    ...plan.items
      .filter((item) => item.state === ITEM_STATES.open)
      .flatMap((item) => {
        const review = item.review ?? plan.roles.review;
        return [item.worker ?? plan.roles.worker, review === "none" ? null : review, ...(item.fallback.length > 0 ? item.fallback : plan.roles.fallback)];
      }),
  ];
  return [...new Map(named.flatMap((seat) => (seat === null ? [] : [[seat.host, seat] as const])).reverse()).values()].reverse();
};

/** The agents of a plan that something is known or unknown about, and were tried or need to be. */
export const useAgentChecks = (plan: Plan): readonly { readonly agent: AgentInfo; readonly seat: Seat }[] => {
  const { agents } = useAgents();
  return seatsOf(plan).flatMap((seat) => {
    const agent = agents.find((each) => each.host === seat.host);
    return agent === undefined ? [] : [{ agent, seat }];
  });
};

/**
 * Whether each agent a plan names can work, before its run needs it. One whose sign-in cannot be
 * read is said so, with the one tiny request that finds out; nothing is sent until it is clicked.
 */
export const AgentChecks = ({ plan, all = false }: Readonly<{ plan: Plan; /** Also offer to try every agent, the ones that look ready too. */ all?: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const catalog = useCatalog();
  const checks = useAgentChecks(plan);
  const shown = checks.filter(({ agent }) => standingOf(agent) !== AGENT_STANDINGS.ready || agent.lastTry !== null);
  const triable = checks.filter(({ agent }) => agent.triable && agent.installed);
  const tryAll = useMutation({ mutationFn: () => Promise.all(triable.map(({ seat }) => catalog.execute(clickCall(TRY_AGENT, { seat: choiceOfSeat(seat) ?? seat.host })))) });
  if (shown.length === 0 && !(all && triable.length > 0)) return null;
  return (
    <Stack gap="xs" data-testid="agent-checks">
      {shown.map(({ agent, seat }) => <TryAgent key={agent.host} agent={agent} seat={seat} />)}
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
