import type { AgentConnection, AgentInfo } from "@contracts/agents";
import { AGENT_TEXT_MAX } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, TextInput } from "@mantine/core";
import { isAdded, useConnectionName } from "@shared/agents/use-agents";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { saveConnection } from "./api";
import { idFor } from "./connection-id";
import { Failure, startHere, useAgentChange } from "./parts";
import { useTypedForm } from "./typed-forms";

/** The short name of an account whose name has no letter a short name can hold. */
const PLAIN_ID = "account";

interface Props {
  readonly agent: AgentInfo;
  /** The account to name again; null adds one. */
  readonly connection: AgentConnection | null;
  /** Told the short name it was saved under, or nothing when the person let it go. */
  readonly onDone: (saved?: string) => void;
}

/** The name of an account. Signing in is the agent's own step, once the account is there. */
export const AccountForm = ({ agent, connection, onDone }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const { t: tCommon } = useTranslation(NAMESPACES.common);
  const change = useAgentChange();
  const nameOf = useConnectionName();
  const start = connection === null ? "" : nameOf(connection);
  const [name, setName] = useState(start);
  const [pressed, setPressed] = useState(false);
  useTypedForm(name !== start);
  const label = name.trim();
  const isTaken = agent.connections.some((each) => isAdded(each) && each.id !== connection?.id && nameOf(each) === label);
  const problem = (): string | undefined => {
    if (isTaken) return t("account.nameTaken");
    return pressed && label === "" ? t("account.nameNeeded") : undefined;
  };
  const save = () => {
    setPressed(true);
    if (label === "" || isTaken) return;
    const id = connection?.id ?? idFor(agent, label, PLAIN_ID);
    change.run(() => saveConnection(agent.host, id, { label, account: true }), () => { onDone(id); });
  };
  return (
    <form onSubmit={(event) => { event.preventDefault(); save(); }} noValidate>
      <Stack gap="xs">
        <TextInput ref={startHere} data-autofocus label={t("connections.label")} description={t("account.nameHint", { agent: agent.title })} error={problem()} maxLength={AGENT_TEXT_MAX} value={name} onChange={(event) => { setName(event.currentTarget.value); }} />
        <Group justify="flex-end" gap="xs">
          <Button size="xs" variant="default" onClick={() => { onDone(); }}>{tCommon("actions.cancel")}</Button>
          <Button size="xs" type="submit" loading={change.busy}>{t(connection === null ? "connections.addThis" : "connections.save")}</Button>
        </Group>
        {change.failed !== null && <Failure cause={change.failed} />}
      </Stack>
    </form>
  );
};
