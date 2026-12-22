import type { AgentInfo, AgentRefusal } from "@contracts/agents";
import { AGENT_REFUSALS, AGENT_TEXT_MAX } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { shortNameOf } from "@core/short-name";
import { Button, Group, Stack, Textarea, TextInput } from "@mantine/core";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { saveConnection } from "./api";
import { Failure, refusalOf, startHere, useAgentChange } from "./parts";
import { useTypedForm } from "./typed-forms";

type Field = "id" | "keyVariable" | "settings";

/** The field a refusal is about, for its reason to stand beside it. */
const REFUSED_FIELDS: Readonly<Partial<Record<AgentRefusal, Field>>> = {
  [AGENT_REFUSALS.connectionId]: "id",
  [AGENT_REFUSALS.keyVariable]: "keyVariable",
  [AGENT_REFUSALS.settingName]: "settings",
  [AGENT_REFUSALS.settingSecret]: "settings",
};

const linesOf = (text: string): string[] => text.split("\n").map((line) => line.trim()).filter((line) => line !== "");

/** Whether a line reads as `NAME=value`, its name not empty. */
const isSetting = (line: string): boolean => line.indexOf("=") > 0;

/** Settings from their `NAME=value` lines. */
const settingsOf = (text: string): Record<string, string> =>
  Object.fromEntries(linesOf(text).filter(isSetting).map((line) => [line.slice(0, line.indexOf("=")).trim(), line.slice(line.indexOf("=") + 1).trim()] as const));

/** A connection of the person's own: another provider, another account, another endpoint. */
export const ConnectionForm = ({ agent, onDone }: Readonly<{ agent: AgentInfo; onDone: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const { t: tCommon } = useTranslation(NAMESPACES.common);
  const change = useAgentChange();
  const [id, setId] = useState("");
  /** The short name follows the name until the person writes one. */
  const [named, setNamed] = useState(false);
  const [label, setLabel] = useState("");
  const [provider, setProvider] = useState("");
  const [keyVariable, setKeyVariable] = useState("");
  const [settings, setSettings] = useState("");
  /** The person has pressed Save, so what is missing is said beside its field from then on. */
  const [pressed, setPressed] = useState(false);
  useTypedForm([label, id, provider, keyVariable, settings].some((text) => text !== ""));
  /** Saving under a name in use would write over that connection. */
  const isTaken = agent.connections.some((connection) => connection.id === id.trim());
  const isLineWrong = !linesOf(settings).every(isSetting);
  const refused = refusalOf(change.failed);
  const refusedField = refused === null ? undefined : REFUSED_FIELDS[refused];
  const refusalAt = (field: Field): string | undefined => (refused !== null && refusedField === field ? t(`refused.${refused}`) : undefined);

  const idProblem = (): string | undefined => {
    if (isTaken) return t("connections.idTaken");
    return pressed && id.trim() === "" ? t("connections.idNeeded") : refusalAt("id");
  };
  const save = () => {
    setPressed(true);
    if (id.trim() === "" || isTaken || isLineWrong) return;
    change.run(
      () =>
        saveConnection(agent.host, id.trim(), {
          ...(label.trim() === "" ? {} : { label: label.trim() }),
          ...(provider.trim() === "" ? {} : { provider: provider.trim() }),
          ...(keyVariable.trim() === "" ? {} : { keyVariable: keyVariable.trim() }),
          environment: settingsOf(settings),
        }),
      onDone,
    );
  };
  return (
    <form onSubmit={(event) => { event.preventDefault(); save(); }} noValidate>
      <Stack gap="xs">
        <TextInput
          ref={startHere}
          label={t("connections.label")}
          maxLength={AGENT_TEXT_MAX}
          value={label}
          onChange={(event) => {
            setLabel(event.currentTarget.value);
            if (!named) setId(shortNameOf(event.currentTarget.value));
          }}
        />
        <TextInput
          label={t("connections.id")}
          description={t("connections.idHint")}
          error={idProblem()}
          value={id}
          onChange={(event) => {
            setNamed(true);
            setId(event.currentTarget.value);
          }}
          dir="ltr"
        />
        <TextInput label={t("connections.providerLabel")} maxLength={AGENT_TEXT_MAX} value={provider} onChange={(event) => { setProvider(event.currentTarget.value); }} />
        <TextInput label={t("connections.keyVariableLabel")} description={t("connections.keyVariableHint")} error={refusalAt("keyVariable")} value={keyVariable} onChange={(event) => { setKeyVariable(event.currentTarget.value); }} dir="ltr" />
        <Textarea
          label={t("connections.settingsLabel")}
          description={t("connections.settingsHint")}
          error={pressed && isLineWrong ? t("connections.settingsLine") : refusalAt("settings")}
          value={settings}
          onChange={(event) => { setSettings(event.currentTarget.value); }}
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
