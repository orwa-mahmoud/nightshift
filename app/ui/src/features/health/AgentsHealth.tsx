import type { AgentInfo } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Button, Group, Skeleton, Stack, Text } from "@mantine/core";
import { FIXES, FixSteps } from "@shared/agents/FixSteps";
import { AGENTS_PAGE_PATHS } from "@shared/agents/paths";
import { SignInAgent } from "@shared/agents/SignInAgent";
import { AGENT_STANDINGS, type AgentEntry, isAgentOffered, standingOf } from "@shared/agents/use-agents";
import { useFormat } from "@shared/format";
import { StateView } from "@shared/ui/StateView";
import { Fragment, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { Fold } from "@shared/ui/parts";
import { agentProblems, type AgentProblem } from "./agent-health";

/** The steps that turn an agent's hooks on, folded so that several agents still fit one look. */
const HooksSteps = ({ agent }: Readonly<{ agent: AgentInfo }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  return (
    <Fold title={t(`fix.title.${FIXES.hooks}`)}>
      <FixSteps fix={FIXES.hooks} host={agent.host} hint={agent.plugin.hooksHint} titled={false} />
    </Fold>
  );
};

/** What sets one problem of an agent right, where the page can do it or say how. */
const REMEDIES: Readonly<Record<AgentProblem, (agent: AgentInfo) => ReactNode>> = {
  signedOut: (agent) => <SignInAgent agent={agent} />,
  hooks: (agent) => <HooksSteps agent={agent} />,
  /** Its own dialog installs or updates it, or says how. */
  plugin: () => null,
};

/** One agent: installed, signed in and running Nightshift's hooks, and what sets a missing one right. */
const AgentRow = ({ agent }: Readonly<{ agent: AgentInfo }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const problems = agentProblems(agent);
  const said = [
    ...(agent.version === null ? [] : [agent.version]),
    ...(agent.plugin.installed && agent.plugin.version !== null ? [t("agents.plugin", { version: agent.plugin.version })] : []),
    ...(standingOf(agent) === AGENT_STANDINGS.unknown ? [t("agents.signInUnknown")] : []),
  ];
  return (
    <Stack gap="xs" data-testid="health-agent" data-host={agent.host} data-problems={problems.join(" ")}>
      <Group justify="space-between" gap="xs">
        <Group gap="xs" style={{ minWidth: 0 }}>
          <Anchor component={Link} to={AGENTS_PAGE_PATHS.one(agent.host)} size="sm" fw={600}>{agent.title}</Anchor>
          <Text size="xs" c="dimmed">{said.join(" · ")}</Text>
        </Group>
        <Group gap={6} wrap="wrap" justify="flex-end">
          {problems.length === 0 && <Badge variant="light" color="teal">{t("agents.ready")}</Badge>}
          {problems.map((problem) => <Badge key={problem} variant="light" color="orange">{t(`agents.problem.${problem}`)}</Badge>)}
          {problems.includes("plugin") && (
            <Button component={Link} to={AGENTS_PAGE_PATHS.one(agent.host)} size="compact-xs" variant="light">
              {t("whatToDo")}
            </Button>
          )}
        </Group>
      </Group>
      {problems.map((problem) => <Fragment key={problem}>{REMEDIES[problem](agent)}</Fragment>)}
    </Stack>
  );
};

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
        return query.data.installed && isAgentOffered(query.data) ? <AgentRow key={host} agent={query.data} /> : null;
      })}
      {missing.length > 0 && <Text size="xs" c="dimmed">{t("agents.missing", { names: format.list(missing.map(({ host }) => titleOf(host))) })}</Text>}
    </Stack>
  );
};
