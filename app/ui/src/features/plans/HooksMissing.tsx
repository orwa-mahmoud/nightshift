import { HOOK_STATES } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { Alert, Anchor, Button, Group, Stack, Text } from "@mantine/core";
import { FixSteps, FIXES } from "@shared/agents/FixSteps";
import { AGENTS_PAGE_PATHS } from "@shared/agents/paths";
import { useAgents, useAgentTitle } from "@shared/agents/use-agents";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

/**
 * The agent a shift is about to start on does not run Nightshift's hooks, or its own record cannot
 * say so: what the shift would go without, the steps that set it right in that agent, and a fresh
 * look once they are done.
 */
export const HooksMissing = ({ host }: Readonly<{ host: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const titleOf = useAgentTitle();
  const query = useAgents().entries.find((entry) => entry.host === host)?.query;
  const plugin = query?.data?.plugin;
  if (query === undefined || plugin === undefined || plugin.hooks === HOOK_STATES.on) return null;
  const agent = titleOf(host);
  const off = plugin.hooks === HOOK_STATES.off;
  return (
    <Alert color={off ? "yellow" : "gray"} variant="light" title={t(off ? "start.hooksOffTitle" : "start.hooksUnknownTitle", { agent })} data-testid="hooks-missing">
      <Stack gap="xs" align="flex-start">
        <Text size="sm">{t(off ? "start.hooksOff" : "start.hooksUnknown", { agent })}</Text>
        {plugin.installed && <FixSteps fix={FIXES.hooks} host={host} hint={plugin.hooksHint} />}
        <Group gap="md">
          <Button size="xs" variant="light" loading={query.isFetching} onClick={() => void query.refetch()}>
            {t("start.hooksAgain")}
          </Button>
          <Anchor component={Link} to={AGENTS_PAGE_PATHS.one(host)} size="sm">
            {t(plugin.installed ? "start.hooksAgents" : "start.hooksInstall", { agent })}
          </Anchor>
        </Group>
      </Stack>
    </Alert>
  );
};
