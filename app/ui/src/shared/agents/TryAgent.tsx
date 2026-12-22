import type { AgentInfo, Seat } from "@contracts/agents";
import { seatText } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { Box, Button, Group, Stack, Text } from "@mantine/core";
import { IconAlertCircle, IconCircleCheck, IconHelpCircle } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { useActionClick } from "../catalog/use-action-click";
import { StateView } from "../ui/StateView";
import { SignInAgent } from "./SignInAgent";
import { TRY_AGENT } from "./try-agent";
import { AGENT_STANDINGS, standingOf, useAgentTitle } from "./use-agents";

/** How an agent stands for work in a line, and the one tiny request that finds out. */
export const TryAgent = ({ agent, seat }: Readonly<{ agent: AgentInfo; /** The model to try it on; left out, its default. */ seat?: Seat }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const title = useAgentTitle();
  const trying = useActionClick(TRY_AGENT);
  const standing = standingOf(agent);
  const ready = standing === AGENT_STANDINGS.ready;
  const needsSignIn = standing === AGENT_STANDINGS.signedOut;
  const unsure = standing === AGENT_STANDINGS.unknown;
  const icon = { size: 18, style: { flex: "none", marginTop: 2 }, "aria-hidden": true } as const;
  return (
    <Stack gap={4} data-testid="try-agent" data-host={agent.host} data-standing={standing}>
      <Group gap="sm" wrap="nowrap" align="flex-start">
        {ready && <IconCircleCheck {...icon} color="var(--mantine-color-teal-text)" />}
        {unsure && <IconHelpCircle {...icon} color="var(--mantine-color-yellow-text)" />}
        {!ready && !unsure && <IconAlertCircle {...icon} color="var(--mantine-color-orange-text)" />}
        <Text size="sm" style={{ flex: 1, minWidth: 0 }}>
          {t(ready && agent.lastTry !== null ? "try.answered" : `try.standing.${standing}`, { agent: title(agent.host) })}
        </Text>
        {agent.triable && standing !== AGENT_STANDINGS.missing && (
          <Button size="compact-xs" variant={needsSignIn ? "subtle" : "light"} loading={trying.pending} onClick={() => { trying.send({ seat: seatText(seat ?? { host: agent.host }) }); }}>
            {t(agent.lastTry === null ? "try.action" : "try.again")}
          </Button>
        )}
      </Group>
      {!ready && agent.lastTry?.said != null && (
        <Text size="xs" c="dimmed" ps={30} dir="auto" style={{ overflowWrap: "anywhere" }}>
          {agent.lastTry.said}
        </Text>
      )}
      {needsSignIn && <Box ps={30}><SignInAgent agent={agent} /></Box>}
      {trying.problem !== null && <StateView state={{ kind: "failed", message: trying.problem }} />}
    </Stack>
  );
};
