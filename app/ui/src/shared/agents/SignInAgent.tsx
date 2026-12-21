import type { AgentInfo } from "@contracts/agents";
import { SIGN_IN_RUNS } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Button, Code, CopyButton, Group, Stack, Text, Tooltip } from "@mantine/core";
import { IconCheck, IconCopy, IconLogin2 } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { useActionClick } from "../catalog/use-action-click";
import { StateView } from "../ui/StateView";
import { SIGN_IN_AGENT } from "./sign-in";
import { useAgentTitle } from "./use-agents";

/** A command to run in a terminal, with a button that copies it. */
const TerminalCommand = ({ command }: Readonly<{ command: string }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  return (
    <Stack gap={4}>
      <Text size="xs" c="dimmed">{t("signIn.terminal")}</Text>
      <Group gap={4} wrap="nowrap">
        <Code block dir="ltr" style={{ flex: 1 }}>{command}</Code>
        <CopyButton value={command}>
          {({ copied, copy }) => (
            <Tooltip label={t(copied ? "signIn.copied" : "signIn.copy")}>
              <ActionIcon variant="subtle" aria-label={t(copied ? "signIn.copied" : "signIn.copy")} onClick={copy}>
                {copied ? <IconCheck size={16} /> : <IconCopy size={16} />}
              </ActionIcon>
            </Tooltip>
          )}
        </CopyButton>
      </Group>
    </Stack>
  );
};

/**
 * Signs an agent in: one button that starts the agent's own sign-in in the browser, and says how it
 * goes until the agent answers as signed in. Its command stands in where the app cannot start it,
 * and beside a sign-in that did not finish. Nothing for an agent with neither.
 */
export const SignInAgent = ({ agent }: Readonly<{ agent: AgentInfo }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const title = useAgentTitle()(agent.host);
  const starting = useActionClick(SIGN_IN_AGENT);
  const { startable, state, said } = agent.signingIn;
  const running = state === SIGN_IN_RUNS.running;
  const failed = state === SIGN_IN_RUNS.failed;
  if (!startable) return agent.signInCommand === null ? null : <TerminalCommand command={agent.signInCommand} />;
  return (
    <Stack gap="xs" data-testid="sign-in-agent" data-state={state}>
      <Group gap="sm">
        <Button size="xs" leftSection={<IconLogin2 size={16} />} loading={starting.pending || running} onClick={() => { starting.send({ host: agent.host }); }}>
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
      {(failed || starting.problem !== null) && agent.signInCommand !== null && <TerminalCommand command={agent.signInCommand} />}
    </Stack>
  );
};
