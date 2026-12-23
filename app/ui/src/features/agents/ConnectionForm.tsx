import type { AgentConnection, AgentInfo, AgentRefusal } from "@contracts/agents";
import { AGENT_REFUSALS, AGENT_TEXT_MAX } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { shortNameOf } from "@core/short-name";
import { Button, Group, PasswordInput, Stack, Textarea, TextInput } from "@mantine/core";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { saveConnection, saveKey } from "./api";
import { Failure, refusalOf, startHere, useAgentChange, useStoreAgent } from "./parts";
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
  [AGENT_REFUSALS.settingName]: "settings",
  [AGENT_REFUSALS.settingCredential]: "settings",
};

const linesOf = (text: string): string[] => text.split("\n").map((line) => line.trim()).filter((line) => line !== "");

/** Whether a line reads as `NAME=value`, its name not empty. */
const isSetting = (line: string): boolean => line.indexOf("=") > 0;

/** Settings from their `NAME=value` lines. */
const settingsOf = (text: string): Record<string, string> =>
  Object.fromEntries(linesOf(text).filter(isSetting).map((line) => [line.slice(0, line.indexOf("=")).trim(), line.slice(line.indexOf("=") + 1).trim()] as const));

/** The boxes as the form opens: empty for a new connection. */
const writtenOf = (connection: AgentConnection | null): Written => ({
  label: connection?.label ?? "",
  id: connection?.id ?? "",
  provider: connection?.provider ?? "",
  keyVariable: connection?.keyVariable ?? "",
  settings: Object.entries(connection?.environment ?? {}).map(([name, value]) => `${name}=${value}`).join("\n"),
});

/** A connection of the person's own: another provider, another account, another endpoint. `connection` is the one to change; null adds one. */
export const ConnectionForm = ({ agent, connection, onDone }: Readonly<{ agent: AgentInfo; connection: AgentConnection | null; onDone: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const { t: tCommon } = useTranslation(NAMESPACES.common);
  const store = useStoreAgent();
  const change = useAgentChange();
  const start = writtenOf(connection);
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
  const save = () => {
    setPressed(true);
    if (id === "" || isTaken || isLineWrong) return;
    if (connection !== null && !isTyped) {
      onDone();
      return;
    }
    const [label, provider, keyVariable] = [written.label.trim(), written.provider.trim(), written.keyVariable.trim()];
    const newKey = takesKey ? key.trim() : "";
    change.run(async () => {
      const saved = await saveConnection(agent.host, id, {
        ...(label === "" ? {} : { label }),
        ...(provider === "" ? {} : { provider }),
        ...(keyVariable === "" ? {} : { keyVariable }),
        environment: settingsOf(written.settings),
      });
      if (newKey === "") return saved;
      // A key that is refused leaves the rest saved, and the page shows it so.
      store(saved);
      return saveKey(agent.host, id, newKey);
    }, onDone);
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
            write(connection === null && !named ? { label, id: shortNameOf(label) } : { label });
          }}
        />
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
        <TextInput
          label={t("connections.keyVariableLabel")}
          description={hasSavedKey && !takesKey ? t("connections.keyUnused") : t("connections.keyVariableHint")}
          error={refusalAt("keyVariable")}
          value={written.keyVariable}
          onChange={(event) => { write({ keyVariable: event.currentTarget.value }); }}
          dir="ltr"
        />
        {hasSavedKey && takesKey && (
          <PasswordInput label={t("connections.newKey")} description={t("connections.keyKept")} error={refusalAt("key")} value={key} onChange={(event) => { setKey(event.currentTarget.value); }} autoComplete="off" dir="ltr" />
        )}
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
        <Group justify="flex-end" gap="xs">
          <Button size="xs" variant="default" onClick={onDone}>
            {tCommon("actions.cancel")}
          </Button>
          <Button size="xs" type="submit" loading={change.busy} disabled={isTaken}>
            {t("connections.save")}
          </Button>
        </Group>
        {change.failed !== null && refusedField === undefined && <Failure cause={change.failed} />}
      </Stack>
    </form>
  );
};
