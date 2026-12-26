import type { AgentConnection, AgentInfo, AgentRefusal } from "@contracts/agents";
import { AGENT_REFUSALS, AGENT_TEXT_MAX, CONNECTION_IDS } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { shortNameOf } from "@core/short-name";
import { Button, Group, PasswordInput, Stack, Text, Textarea, TextInput, UnstyledButton } from "@mantine/core";
import { isAdded, useConnectionName } from "@shared/agents/use-agents";
import { OpenArrow } from "@shared/ui/reading-arrows";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { saveConnection } from "./api";
import { Failure, refusalOf, startHere, useAgentChange } from "./parts";
import { useTypedForm } from "./typed-forms";

const FIELDS = ["label", "id", "provider", "keyVariable", "settings"] as const;
/** What the form's boxes hold; a connection's key has its own, since what is saved of it never comes back. */
type Written = Readonly<Record<(typeof FIELDS)[number], string>>;

type RefusedField = "id" | "keyVariable" | "key" | "settings";

/** The field a refusal is about, for its reason to stand beside it. */
const REFUSED_FIELDS: Readonly<Partial<Record<AgentRefusal, RefusedField>>> = {
  [AGENT_REFUSALS.connectionId]: "id",
  [AGENT_REFUSALS.keyVariable]: "keyVariable",
  [AGENT_REFUSALS.keyShape]: "key",
  [AGENT_REFUSALS.noKeychain]: "key",
  [AGENT_REFUSALS.settingName]: "settings",
  [AGENT_REFUSALS.settingCredential]: "settings",
};

const linesOf = (text: string): string[] => text.split("\n").map((line) => line.trim()).filter((line) => line !== "");

/** Whether a line reads as `NAME=value`, its name not empty. */
const isSetting = (line: string): boolean => line.indexOf("=") > 0;

/** Settings from their `NAME=value` lines. */
const settingsOf = (text: string): Record<string, string> =>
  Object.fromEntries(linesOf(text).filter(isSetting).map((line) => [line.slice(0, line.indexOf("=")).trim(), line.slice(line.indexOf("=") + 1).trim()] as const));

/** `base`, or with the first number from 2 on that makes it a word nothing has yet. */
const freeOf = (base: string, separator: string, isTaken: (word: string) => boolean): string => {
  let word = base;
  let count = 1;
  while (isTaken(word)) {
    count += 1;
    word = `${base}${separator}${String(count)}`;
  }
  return word;
};

/** The short name a new connection takes from its name, one the agent has none of; a name in another script gives the plain one. */
const idFor = (agent: AgentInfo, label: string): string => {
  const short = shortNameOf(label);
  return freeOf(short === "" ? CONNECTION_IDS.apiKey : short, "-", (id) => agent.connections.some((each) => each.id === id));
};

/** The variable the agent reads its API key from. */
const keyVariableOf = (agent: AgentInfo): string => agent.connections.find((each) => each.id === CONNECTION_IDS.apiKey)?.keyVariable ?? "";

/** The boxes as the form opens: for a new connection, another API key of the agent under the name `label`. */
const writtenOf = (agent: AgentInfo, connection: AgentConnection | null, label: string): Written => ({
  label: connection === null ? label : (connection.label ?? ""),
  id: connection?.id ?? idFor(agent, label),
  provider: connection?.provider ?? "",
  keyVariable: connection === null ? keyVariableOf(agent) : (connection.keyVariable ?? ""),
  settings: Object.entries(connection?.environment ?? {}).map(([name, value]) => `${name}=${value}`).join("\n"),
});

interface Props {
  readonly agent: AgentInfo;
  /** The one to change; null adds one. */
  readonly connection: AgentConnection | null;
  readonly keychainAvailable: boolean;
  /** Told the short name it was saved under, or nothing when the person let it go. */
  readonly onDone: (saved?: string) => void;
}

/** An API key and its name, and folded under them what a connection to another provider, account or address needs. */
export const ConnectionForm = ({ agent, connection, keychainAvailable, onDone }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const { t: tCommon } = useTranslation(NAMESPACES.common);
  const change = useAgentChange();
  const nameOf = useConnectionName();
  const [start] = useState(() => {
    const names = new Set(agent.connections.filter(isAdded).map(nameOf));
    return writtenOf(agent, connection, freeOf(t("connections.kind.api-key"), " ", (name) => names.has(name)));
  });
  const [more, setMore] = useState(false);
  const [written, setWritten] = useState(start);
  const [key, setKey] = useState("");
  /** The short name follows the name until the person writes one. */
  const [named, setNamed] = useState(false);
  /** The person has pressed Save, so what is missing is said beside its field from then on. */
  const [pressed, setPressed] = useState(false);
  const isTyped = key !== "" || FIELDS.some((field) => written[field] !== start[field]);
  useTypedForm(isTyped);
  const write = (typed: Partial<Written>) => { setWritten((now) => ({ ...now, ...typed })); };

  const id = written.id.trim();
  /** Saving a new one under a name in use would write over that connection. */
  const isTaken = connection === null && agent.connections.some((each) => each.id === id);
  const isLineWrong = !linesOf(written.settings).every(isSetting);
  const hasSavedKey = connection?.hasKey === true;
  const takesKey = written.keyVariable.trim() !== "";
  const refused = refusalOf(change.failed);
  const refusedField = refused === null ? undefined : REFUSED_FIELDS[refused];
  const refusalAt = (field: RefusedField): string | undefined => (refused !== null && refusedField === field ? t(`refused.${refused}`) : undefined);

  const idProblem = (): string | undefined => {
    if (isTaken) return t("connections.idTaken");
    return pressed && id === "" ? t("connections.idNeeded") : refusalAt("id");
  };
  /** A new connection that names a variable needs the key that travels in it. */
  const isKeyMissing = connection === null && takesKey && key.trim() === "";
  const isMoreWrong = idProblem() !== undefined || (pressed && isLineWrong) || refusalAt("keyVariable") !== undefined || refusalAt("settings") !== undefined;
  /** The agent's first key always travels in the agent's own variable. */
  const isAgentKey = connection?.id === CONNECTION_IDS.apiKey;
  const save = () => {
    setPressed(true);
    if (id === "" || isTaken || isLineWrong || isKeyMissing) return;
    if (connection !== null && !isTyped) {
      onDone();
      return;
    }
    const [label, provider, keyVariable] = [written.label.trim(), written.provider.trim(), written.keyVariable.trim()];
    const newKey = takesKey ? key.trim() : "";
    const settings = {
      ...(label === "" ? {} : { label }),
      ...(provider === "" ? {} : { provider }),
      ...(keyVariable === "" ? {} : { keyVariable }),
      environment: settingsOf(written.settings),
      ...(newKey === "" ? {} : { key: newKey }),
    };
    change.run(() => saveConnection(agent.host, id, settings), () => { onDone(id); });
  };
  return (
    <form onSubmit={(event) => { event.preventDefault(); save(); }} noValidate>
      <Stack gap="xs">
        <TextInput
          ref={startHere}
          data-autofocus
          label={t("connections.label")}
          maxLength={AGENT_TEXT_MAX}
          value={written.label}
          onChange={(event) => {
            const label = event.currentTarget.value;
            write(connection === null && !named ? { label, id: idFor(agent, label) } : { label });
          }}
        />
        {takesKey && !keychainAvailable && <Text size="sm" c="dimmed">{t("key.noKeychain")}</Text>}
        {takesKey && keychainAvailable && (
          <PasswordInput
            label={hasSavedKey ? t("connections.newKey") : t("connections.kind.api-key")}
            description={hasSavedKey ? t("connections.keyKept") : t("key.hint", { agent: agent.title })}
            error={pressed && isKeyMissing ? t("key.needed") : refusalAt("key")}
            value={key}
            onChange={(event) => { setKey(event.currentTarget.value); }}
            autoComplete="off"
            dir="ltr"
          />
        )}
        <UnstyledButton type="button" aria-expanded={more || isMoreWrong} onClick={() => { setMore(!more); }}>
          <Group gap={6} wrap="nowrap">
            <OpenArrow open={more || isMoreWrong} size={16} />
            <Text size="sm">{t("connections.more")}</Text>
          </Group>
        </UnstyledButton>
        {(more || isMoreWrong) && (
          <Stack gap="xs" ps="md">
            <TextInput
              label={t("connections.id")}
              description={connection === null ? t("connections.idHint") : t("connections.idKept")}
              error={idProblem()}
              value={written.id}
              onChange={(event) => {
                setNamed(true);
                write({ id: event.currentTarget.value });
              }}
              disabled={connection !== null}
              dir="ltr"
            />
            <TextInput label={t("connections.providerLabel")} maxLength={AGENT_TEXT_MAX} value={written.provider} onChange={(event) => { write({ provider: event.currentTarget.value }); }} />
            {!isAgentKey && <TextInput
              label={t("connections.keyVariableLabel")}
              description={hasSavedKey && !takesKey ? t("connections.keyUnused") : t("connections.keyVariableHint")}
              error={refusalAt("keyVariable")}
              value={written.keyVariable}
              onChange={(event) => { write({ keyVariable: event.currentTarget.value }); }}
              dir="ltr"
            />}
            <Textarea
              label={t("connections.settingsLabel")}
              description={t("connections.settingsHint")}
              error={pressed && isLineWrong ? t("connections.settingsLine") : refusalAt("settings")}
              value={written.settings}
              onChange={(event) => { write({ settings: event.currentTarget.value }); }}
              autosize
              minRows={2}
              dir="ltr"
            />
          </Stack>
        )}
        <Group justify="flex-end" gap="xs">
          <Button size="xs" variant="default" onClick={() => { onDone(); }}>
            {tCommon("actions.cancel")}
          </Button>
          <Button size="xs" type="submit" loading={change.busy} disabled={isTaken}>
            {t(connection === null ? "connections.addThis" : "connections.save")}
          </Button>
        </Group>
        {change.failed !== null && refusedField === undefined && <Failure cause={change.failed} />}
      </Stack>
    </form>
  );
};
