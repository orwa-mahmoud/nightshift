import type { AgentInfo } from "@contracts/agents";
import { CONNECTION_IDS } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Radio, Select, Stack, Text } from "@mantine/core";
import { HostMark } from "@shared/agents/HostMark";
import { type AgentEntry, isAdded, useAgentTitle } from "@shared/agents/use-agents";
import { Dialog } from "@shared/ui/Dialog";
import { QueryState } from "@shared/ui/QueryState";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { InstallSteps } from "./AgentDialog";
import { AccountForm } from "./AccountForm";
import { addSubscription } from "./api";
import { ConnectionForm } from "./ConnectionForm";
import { Failure, useAgentChange } from "./parts";
import { TypedForms, useTypedForms } from "./typed-forms";

const WAYS = { subscription: "subscription", account: "account", apiKey: "api-key" } as const;
type Way = (typeof WAYS)[keyof typeof WAYS];

/** The ways an agent can still be connected: its subscription while it is not there, then as many other accounts and keys as the person wants. */
const waysOf = (agent: AgentInfo): readonly Way[] => {
  const hasSubscription = agent.connections.some((each) => each.id === CONNECTION_IDS.signIn && isAdded(each));
  return [
    ...(hasSubscription ? [] : [WAYS.subscription]),
    ...(hasSubscription && agent.capabilities.accounts ? [WAYS.account] : []),
    ...(agent.takesApiKey ? [WAYS.apiKey] : []),
  ];
};

interface WayProps {
  readonly agent: AgentInfo;
  readonly keychainAvailable: boolean;
  readonly onAdded: (connection: string) => void;
  readonly onCancel: () => void;
}

/** How the chosen agent is connected, and what that way asks for. */
const PickWay = ({ agent, keychainAvailable, onAdded, onCancel }: Readonly<WayProps>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const { t: tCommon } = useTranslation(NAMESPACES.common);
  const change = useAgentChange();
  const [picked, setPicked] = useState<Way | null>(null);
  const ways = waysOf(agent);
  const oneAccount = agent.capabilities.accounts ? null : <Text size="sm" c="dimmed">{t("add.oneAccount", { agent: agent.title })}</Text>;
  if (ways.length === 0) return <Stack gap="xs"><Text size="sm">{t("add.nothingLeft", { agent: agent.title })}</Text>{oneAccount}</Stack>;
  const way = ways.length === 1 ? ways[0] : (ways.find((each) => each === picked) ?? null);
  return (
    <Stack gap="md">
      {ways.length > 1 && (
        <Radio.Group label={t("add.way")} value={way ?? null} onChange={(value) => { setPicked(ways.find((each) => each === value) ?? null); }}>
          <Stack gap="xs" mt={6}>
            {ways.map((each) => <Radio key={each} value={each} label={t(`connection.${each}`)} description={t(`add.about.${each}`, { agent: agent.title })} />)}
          </Stack>
        </Radio.Group>
      )}
      {way === WAYS.account && <AccountForm agent={agent} connection={null} onDone={(saved) => { if (saved === undefined) onCancel(); else onAdded(saved); }} />}
      {way === WAYS.apiKey && (
        <ConnectionForm agent={agent} connection={null} keychainAvailable={keychainAvailable} onDone={(saved) => { if (saved === undefined) onCancel(); else onAdded(saved); }} />
      )}
      {way !== WAYS.apiKey && way !== WAYS.account && (
        <Group justify="flex-end" gap="xs">
          <Button size="xs" variant="default" onClick={onCancel}>{tCommon("actions.cancel")}</Button>
          <Button size="xs" disabled={way === null} loading={change.busy} onClick={() => { change.run(() => addSubscription(agent.host), () => { onAdded(CONNECTION_IDS.signIn); }); }}>
            {t("connections.addThis")}
          </Button>
        </Group>
      )}
      {oneAccount}
      {change.failed !== null && <Failure cause={change.failed} />}
    </Stack>
  );
};

interface Props {
  readonly entries: readonly AgentEntry[];
  /** The agent it starts with, or empty for none; null while the window is closed. */
  readonly host: string | null;
  readonly keychainAvailable: boolean;
  readonly onPick: (host: string) => void;
  readonly onAdded: (host: string, connection: string) => void;
  readonly onClose: () => void;
}

/** Adds a connection: first the agent, then its subscription or an API key. An agent that is not on the computer says how to get it. */
export const AddConnection = ({ entries, host, keychainAvailable, onPick, onAdded, onClose }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const title = useAgentTitle();
  const { setTyped, close, question } = useUnsaved(onClose);
  const tell = useTypedForms(setTyped);
  const entry = entries.find((each) => each.host === host);
  const agent = entry?.query.data;
  const labelOf = (each: AgentEntry): string => (each.query.data?.installed === false ? `${title(each.host)} · ${t("installed.no")}` : title(each.host));
  return (
    <>
      <Dialog opened={host !== null} onClose={close} title={t("add.title")}>
        <TypedForms.Provider value={tell}>
          <Stack gap="md">
            <Select
              data-autofocus
              label={t("columns.agent")}
              placeholder={t("add.pick")}
              data={entries.map((each) => ({ value: each.host, label: labelOf(each) }))}
              value={entry?.host ?? null}
              leftSection={entry === undefined ? undefined : <HostMark host={entry.host} size={16} />}
              renderOption={({ option }) => <Group gap="xs" wrap="nowrap"><HostMark host={option.value} size={16} />{option.label}</Group>}
              onChange={(value) => { if (value !== null) onPick(value); }}
              allowDeselect={false}
            />
            {entry !== undefined && (
              <QueryState isPending={entry.query.isPending} error={entry.query.error} hasData={agent !== undefined} onRetry={() => void entry.query.refetch()}>
                {agent?.installed === false && <InstallSteps agent={agent} looking={entry.query.isFetching} onLook={() => void entry.query.refetch()} />}
                {agent?.installed === true && <PickWay key={agent.host} agent={agent} keychainAvailable={keychainAvailable} onAdded={(connection) => { onAdded(agent.host, connection); }} onCancel={onClose} />}
              </QueryState>
            )}
          </Stack>
        </TypedForms.Provider>
      </Dialog>
      {question}
    </>
  );
};
