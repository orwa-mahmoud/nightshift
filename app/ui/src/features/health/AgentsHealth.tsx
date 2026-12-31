import type { AgentConnection, AgentInfo } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Button, Group, Skeleton, Stack, Text } from "@mantine/core";
import { FIXES, FixSteps } from "@shared/agents/FixSteps";
import { AGENTS_PAGE_PATHS } from "@shared/agents/paths";
import { SignInAgent } from "@shared/agents/SignInAgent";
import { AGENT_STANDINGS, type AgentEntry, agentOn, isAdded, isAgentOffered, useConnectionName } from "@shared/agents/use-agents";
import { useFormat } from "@shared/format";
import { StateView } from "@shared/ui/StateView";
import { Fragment, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { Fold } from "@shared/ui/parts";
import { agentProblems, type AgentProblem, standingOn } from "./agent-health";

/** What a row is about: an agent, or one account of it. */
interface Row {
  readonly agent: AgentInfo;
  readonly account?: AgentConnection | undefined;
}

/** The steps that turn an agent's hooks on, folded so that several agents still fit one look. */
const HooksSteps = ({ agent, account }: Readonly<Row>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  return (
    <Fold title={t(`fix.title.${FIXES.hooks}`)}>
      <FixSteps fix={FIXES.hooks} host={agent.host} hint={agentOn(agent, account).plugin.hooksHint} prefix={account?.account?.terminalPrefix} titled={false} />
    </Fold>
  );
};

/** What sets one problem of an agent right, where the page can do it or say how. */
const REMEDIES: Readonly<Record<AgentProblem, (row: Row) => ReactNode>> = {
  /** Its button stands at the end of the agent's own line; a command to copy takes a line under it. */
  signedOut: ({ agent, account }) => (agentOn(agent, account).signingIn.startable ? null : <SignInAgent agent={agent} connection={account} />),
  hooks: (row) => <HooksSteps {...row} />,
  /** Its own dialog installs or updates it, or says how. */
  plugin: () => null,
};

/** One agent: installed, signed in and running Nightshift's hooks, and what sets a missing one right. */
const AgentRow = ({ agent, account }: Readonly<Row>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const connectionName = useConnectionName();
  const problems = agentProblems(agent, account);
  const { plugin, signingIn } = agentOn(agent, account);
  const page = AGENTS_PAGE_PATHS.one(agent.host, account?.id);
  const title = account === undefined ? agent.title : `${agent.title} · ${connectionName(account)}`;
  const said = [
    ...(agent.version === null ? [] : [agent.version]),
    ...(plugin.installed && plugin.version !== null ? [t("agents.plugin", { version: plugin.version })] : []),
    ...(standingOn(agent, account) === AGENT_STANDINGS.unknown ? [t("agents.signInUnknown")] : []),
  ];
  return (
    <Stack gap="xs" data-testid="health-agent" data-host={agent.host} data-problems={problems.join(" ")}>
      <Group justify="space-between" gap="xs">
        <Group gap="xs" style={{ minWidth: 0 }}>
          <Anchor component={Link} to={page} size="sm" fw={600}>{title}</Anchor>
          <Text size="xs" c="dimmed">{said.join(" · ")}</Text>
        </Group>
        <Group gap={6} wrap="wrap" justify="flex-end">
          {problems.length === 0 && <Badge variant="light" color="teal">{t("agents.ready")}</Badge>}
          {problems.map((problem) => <Badge key={problem} variant="light" color="orange">{t(`agents.problem.${problem}`)}</Badge>)}
          {problems.includes("plugin") && (
            <Button component={Link} to={page} size="compact-xs" variant="light">
              {t("whatToDo")}
            </Button>
          )}
          {problems.includes("signedOut") && signingIn.startable && <SignInAgent agent={agent} connection={account} />}
        </Group>
      </Group>
      {problems.map((problem) => <Fragment key={problem}>{REMEDIES[problem]({ agent, account })}</Fragment>)}
    </Stack>
  );
};

/** An agent, and under it each of its accounts, which signs in and runs Nightshift by itself. */
const AgentRows = ({ agent }: Readonly<{ agent: AgentInfo }>) => (
  <>
    <AgentRow agent={agent} />
    {agent.connections.filter((each) => each.account !== null && isAdded(each)).map((account) => <AgentRow key={account.id} agent={agent} account={account} />)}
  </>
);

/** The agents on this computer. One that is not installed is only named: nobody needs them all. */
export const AgentsHealth = ({ entries, titleOf }: Readonly<{ entries: readonly AgentEntry[]; titleOf: (host: string) => string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const missing = entries.filter(({ query }) => query.data?.installed === false);
  return (
    <Stack gap="md">
      {entries.map(({ host, query }) => {
        if (query.data === undefined) {
          return query.error === null ? <Skeleton key={host} height={22} radius="sm" /> : <StateView key={host} state={{ kind: "failed", message: t("agents.unread", { agent: titleOf(host) }), onRetry: () => void query.refetch() }} />;
        }
        return query.data.installed && isAgentOffered(query.data) ? <AgentRows key={host} agent={query.data} /> : null;
      })}
      {missing.length > 0 && <Text size="xs" c="dimmed">{t("agents.missing", { names: format.list(missing.map(({ host }) => titleOf(host))) })}</Text>}
    </Stack>
  );
};
