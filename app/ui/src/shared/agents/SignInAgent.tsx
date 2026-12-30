import type { AgentConnection, AgentInfo } from "@contracts/agents";
import { SIGN_IN_RUNS } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { IconLogin2 } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { useActionClick } from "../catalog/use-action-click";
import { CopyLine } from "../ui/CopyLine";
import { StateView } from "../ui/StateView";
import { SIGN_IN_AGENT } from "./sign-in";
import { accountOf, agentOn, useAgentTitle, useConnectionName } from "./use-agents";

/** A command to run in a terminal. */
const TerminalCommand = ({ command }: Readonly<{ command: string }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  return (
    <Stack gap={4}>
      <Text size="xs" c="dimmed">{t("signIn.terminal")}</Text>
      <CopyLine value={command} />
    </Stack>
  );
};

/**
 * Signs an agent in: one button that starts the agent's own sign-in in the browser, and says how it
 * goes until the agent answers as signed in. Its command stands in where the app cannot start it,
 * and beside a sign-in that did not finish. Nothing for an agent with neither.
 */
export const SignInAgent = ({ agent, connection }: Readonly<{ agent: AgentInfo; /** The connection to sign in; an account has a sign-in of its own. */ connection?: AgentConnection | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const titleOf = useAgentTitle();
  const connectionName = useConnectionName();
  const title = connection?.account == null ? titleOf(agent.host) : `${titleOf(agent.host)} · ${connectionName(connection)}`;
  const starting = useActionClick(SIGN_IN_AGENT);
  const { signingIn, signInCommand } = agentOn(agent, connection);
  const { startable, state, said } = signingIn;
  const running = state === SIGN_IN_RUNS.running;
  const failed = state === SIGN_IN_RUNS.failed;
  if (!startable) return signInCommand === null ? null : <TerminalCommand command={signInCommand} />;
  return (
    <Stack gap="xs" data-testid="sign-in-agent" data-state={state}>
      <Group gap="sm">
        <Button size="xs" leftSection={<IconLogin2 size={16} />} loading={starting.pending || running} onClick={() => { starting.send({ host: agent.host, ...accountOf(connection) }); }}>
          {t("signIn.action", { agent: title })}
        </Button>
        {running && <Text size="sm" role="status">{t("signIn.running")}</Text>}
      </Group>
      {failed && (
        <Text size="sm" role="alert">
          {t("signIn.failed")}
          {said !== null && <Text span size="sm" c="dimmed"> <bdi>{said}</bdi></Text>}
        </Text>
      )}
      {starting.problem !== null && <StateView state={{ kind: "failed", message: starting.problem }} />}
      {(failed || starting.problem !== null) && signInCommand !== null && <TerminalCommand command={signInCommand} />}
    </Stack>
  );
};
