import type { AgentConnection, AgentInfo, AgentRefusal } from "@contracts/agents";
import { AGENT_REFUSALS, CONNECTION_IDS, PLUGIN_STATES } from "@contracts/agents";
import type { OldCopy } from "@contracts/updates";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Badge, Stack, Title } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { useFailureText } from "@shared/api/failure";
import { takeAnswer } from "@shared/api/take-answer";
import { StateView } from "@shared/ui/StateView";
import { accountOf, agentOn, useAgentTitle, useConnectionName } from "@shared/agents/use-agents";
import { useUpdates } from "@shared/updates/use-updates";
import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { useWhileShown } from "@shared/hooks/use-while-shown";

export type AgentsT = TFunction<typeof NAMESPACES.agents>;

export const installedText = (t: AgentsT, agent: AgentInfo): string => {
  if (!agent.installed) return t("installed.no");
  return agent.version === null ? t("installed.noVersion") : t("installed.version", { version: agent.version });
};

/** An entry's name: the agent's alone for its subscription, and with the connection's name for every other. */
export const useEntryName = (): ((host: string, id: string, connection: AgentConnection | undefined) => string) => {
  const title = useAgentTitle();
  const connectionName = useConnectionName();
  return (host, id, connection) => {
    if (id === CONNECTION_IDS.signIn) return title(host);
    const name = connection === undefined ? id : connectionName(connection);
    return `${title(host)} · ${name}`;
  };
};

/** Keeps an agent's row current from an answer that already carries it. */
export const useStoreAgent = () => {
  const queryClient = useQueryClient();
  return (agent: AgentInfo) => { takeAnswer(queryClient, QUERY_KEYS.agent(agent.host), agent); };
};

export const Section = ({ title, children }: Readonly<{ title: string; children: ReactNode }>) => (
  <Stack gap={6}>
    <Title order={3} size="h5">
      {title}
    </Title>
    {children}
  </Stack>
);

/**
 * Whether the agent's shifts wait on its own Nightshift copy: the app read the copy, and it is missing,
 * has no core, or is too old for this app. A copy the app cannot inspect is not called either way.
 */
export const shiftsWaitOnCopy = (agent: Pick<AgentInfo, "plugin">): boolean => agent.plugin.state !== PLUGIN_STATES.unknown && !(agent.plugin.installed && agent.plugin.compatible);

/** The agent's older copy of Nightshift, or its account's, when a newer one is out. */
export const useOldCopy = (agent: AgentInfo, connection: AgentConnection | undefined): OldCopy | undefined => {
  const account = accountOf(connection).connection ?? null;
  return useUpdates().data?.plugin.old.find((copy) => copy.host === agent.host && copy.connection === account);
};

export const PluginState = ({ agent, connection }: Readonly<{ agent: AgentInfo; connection: AgentConnection | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const { plugin } = agentOn(agent, connection);
  const behind = useOldCopy(agent, connection) !== undefined;
  if (plugin.state === PLUGIN_STATES.skillsOnly) return <Badge variant="light" color="orange">{t("plugin.skillsOnly")}</Badge>;
  if (plugin.state === PLUGIN_STATES.unusable) return <Badge variant="light" color="orange">{t("plugin.unusable")}</Badge>;
  if (plugin.state === PLUGIN_STATES.unknown) return <Badge variant="light" color="yellow">{t("plugin.unknown")}</Badge>;
  if (!plugin.installed) return <Badge variant="light" color="gray">{t("plugin.missing")}</Badge>;
  if (!plugin.compatible) return <Badge variant="light" color="orange">{t("plugin.old")}</Badge>;
  if (behind) return <Badge variant="light" color="orange">{t("plugin.behind")}</Badge>;
  return (
    <Badge variant="light" color="teal">
      {plugin.version === null ? t("plugin.currentNoVersion") : t("plugin.current", { version: plugin.version })}
    </Badge>
  );
};

/** The reason a refused change names, when the page has words for it. */
export const refusalOf = (cause: unknown): AgentRefusal | null => {
  if (!(cause instanceof ApiError) || typeof cause.body !== "object" || cause.body === null || !("reason" in cause.body)) return null;
  const { reason } = cause.body;
  return Object.values(AGENT_REFUSALS).find((candidate) => candidate === reason) ?? null;
};

/** A call's failure in the person's words: why the change was refused when the server named a reason, else what went wrong. */
export const Failure = ({ cause }: Readonly<{ cause: unknown }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const failure = useFailureText();
  const reason = refusalOf(cause);
  return <StateView state={{ kind: "failed", message: reason === null ? failure(cause) : t(`refused.${reason}`) }} />;
};

/** A form opened inside the dialog starts at its first field, which also brings it into view. */
export const startHere = (field: HTMLInputElement | null): void => { field?.focus(); };

/** Runs one change to an agent, keeps its row current from the answer, and holds the failure for the form that asked. */
export const useAgentChange = () => {
  const store = useStoreAgent();
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState<unknown>(null);
  const andThen = useWhileShown((then: (() => void) | undefined) => { then?.(); });
  const run = (work: () => Promise<AgentInfo>, then?: () => void) => {
    setFailed(null);
    setBusy(true);
    work()
      .then(
        (agent) => {
          store(agent);
          andThen(then);
        },
        (cause: unknown) => { setFailed(cause); },
      )
      .finally(() => { setBusy(false); });
  };
  return { run, busy, failed };
};
