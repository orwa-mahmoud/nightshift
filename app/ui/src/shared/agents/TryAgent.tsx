import type { AgentConnection, AgentInfo, Seat } from "@contracts/agents";
import { CONNECTION_KINDS, seatText } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { Box, Button, Group, Stack, Text } from "@mantine/core";
import { IconAlertCircle, IconCircleCheck, IconHelpCircle } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { useActionClick } from "../catalog/use-action-click";
import { StateView } from "../ui/StateView";
import { SignInAgent } from "./SignInAgent";
import { TRY_AGENT } from "./try-agent";
import { AGENT_STANDINGS, connectionStanding, standingOf, useAgentTitle } from "./use-agents";

/** How an agent stands for work in a line, and the one tiny request that finds out. */
export const TryAgent = ({ agent, connection, seat }: Readonly<{ agent: AgentInfo; /** The connection it is about; left out, what the agent runs on by default. */ connection?: AgentConnection; /** The model to try it on; left out, its default. */ seat?: Seat }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const title = useAgentTitle();
  const trying = useActionClick(TRY_AGENT);
  const standing = connection === undefined ? standingOf(agent) : connectionStanding(agent, connection);
  const { lastTry } = connection ?? agent;
  /** A key is saved, missing or refused; only the agent's own sign-in is signed in or out. */
  const isKey = connection !== undefined && connection.kind !== CONNECTION_KINDS.signIn;
  const ready = standing === AGENT_STANDINGS.ready;
  const needsSignIn = standing === AGENT_STANDINGS.signedOut && !isKey;
  const words = isKey && (ready || standing === AGENT_STANDINGS.signedOut) ? (`try.key.${standing}` as const) : (`try.standing.${standing}` as const);
  const unsure = standing === AGENT_STANDINGS.unknown;
  const icon = { size: 18, style: { flex: "none", marginTop: 2 }, "aria-hidden": true } as const;
  return (
    <Stack gap={4} data-testid="try-agent" data-host={agent.host} data-standing={standing}>
      <Group gap="sm" wrap="nowrap" align="flex-start">
        {ready && <IconCircleCheck {...icon} color="var(--mantine-color-teal-text)" />}
        {unsure && <IconHelpCircle {...icon} color="var(--mantine-color-yellow-text)" />}
        {!ready && !unsure && <IconAlertCircle {...icon} color="var(--mantine-color-orange-text)" />}
        <Text size="sm" style={{ flex: 1, minWidth: 0 }}>
          {t(ready && lastTry !== null ? "try.answered" : words, { agent: title(agent.host) })}
        </Text>
        {agent.triable && standing !== AGENT_STANDINGS.missing && standing !== AGENT_STANDINGS.noKey && (
          <Button size="compact-xs" variant={needsSignIn ? "subtle" : "light"} loading={trying.pending} onClick={() => { trying.send({ seat: seatText(seat ?? { host: agent.host, ...(connection === undefined ? {} : { connection: connection.id }) }) }); }}>
            {t(lastTry === null ? "try.action" : "try.again")}
          </Button>
        )}
      </Group>
      {!ready && lastTry?.said != null && (
        <Text size="xs" c="dimmed" ps={30} dir="auto" style={{ overflowWrap: "anywhere" }}>
          {lastTry.said}
        </Text>
      )}
      {needsSignIn && <Box ps={30}><SignInAgent agent={agent} connection={connection} /></Box>}
      {trying.problem !== null && <StateView state={{ kind: "failed", message: trying.problem }} />}
    </Stack>
  );
};
