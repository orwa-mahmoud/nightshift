import { HOOK_STATES } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { Alert, Anchor, Button, Group, Stack, Text } from "@mantine/core";
import { FixSteps, FIXES } from "@shared/agents/FixSteps";
import { AGENTS_PAGE_PATHS } from "@shared/agents/paths";
import { agentOn, connectionOf, useAgents, useAgentTitle, useConnectionName } from "@shared/agents/use-agents";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

/**
 * The agent a shift is about to start on does not run Nightshift's hooks, or its own record cannot
 * say so: what the shift would go without, the steps that set it right in that agent, and a fresh
 * look once they are done.
 */
export const HooksMissing = ({ host, connection }: Readonly<{ host: string; /** The connection it starts on; left out, the agent's default one. */ connection?: string | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const titleOf = useAgentTitle();
  const connectionName = useConnectionName();
  const query = useAgents().entries.find((entry) => entry.host === host)?.query;
  const on = query?.data === undefined ? undefined : connectionOf(query.data, connection);
  const plugin = query?.data === undefined ? undefined : agentOn(query.data, on).plugin;
  if (query === undefined || plugin === undefined || plugin.hooks === HOOK_STATES.on) return null;
  const agent = on?.account == null ? titleOf(host) : `${titleOf(host)} · ${connectionName(on)}`;
  const off = plugin.hooks === HOOK_STATES.off;
  return (
    <Alert color={off ? "yellow" : "gray"} variant="light" title={t(off ? "start.hooksOffTitle" : "start.hooksUnknownTitle", { agent })} data-testid="hooks-missing">
      <Stack gap="xs" align="flex-start">
        <Text size="sm">{t(off ? "start.hooksOff" : "start.hooksUnknown", { agent })}</Text>
        {plugin.installed && <FixSteps fix={FIXES.hooks} host={host} hint={plugin.hooksHint} prefix={on?.account?.terminalPrefix} />}
        <Group gap="md">
          <Button size="xs" variant="light" loading={query.isFetching} onClick={() => void query.refetch()}>
            {t("start.hooksAgain")}
          </Button>
          <Anchor component={Link} to={AGENTS_PAGE_PATHS.one(host, on?.account == null ? undefined : on.id)} size="sm">
            {t(plugin.installed ? "start.hooksAgents" : "start.hooksInstall", { agent })}
          </Anchor>
        </Group>
      </Stack>
    </Alert>
  );
};
