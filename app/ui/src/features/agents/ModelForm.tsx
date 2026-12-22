import type { AgentConnection, AgentInfo, AgentModel, ModelSettings } from "@contracts/agents";
import { AGENT_REFUSALS, AGENT_TEXT_MAX, EFFORT_SUPPORT } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { thousandsMark } from "@core/format";
import { Button, Group, NumberInput, Stack, TextInput } from "@mantine/core";
import { useAgents } from "@shared/agents/use-agents";
import { isWholeWithin } from "@shared/hooks/use-saved-number";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { saveModel } from "./api";
import { Failure, refusalOf, startHere, useAgentChange } from "./parts";
import { useTypedForm } from "./typed-forms";
import { knownWords, WordsPick } from "./WordsPick";

/** What a person wrote in the form; an empty window is none stated. */
interface Written {
  readonly alias: string;
  readonly contextWindow: number | null;
  readonly capabilities: readonly string[];
  readonly efforts: readonly string[];
}

const isWindow = isWholeWithin(1);

const isSame = (one: readonly string[], other: readonly string[]): boolean => one.length === other.length && one.every((word, at) => word === other[at]);
const orCleared = (words: readonly string[]): readonly string[] | null => (words.length === 0 ? null : words);

/** Only what differs from the model as it stands: the rest stays the agent's own to say, and an emptied field goes back to it. */
const changesOf = (model: AgentModel | null, { alias, contextWindow, capabilities, efforts }: Written): ModelSettings => ({
  ...(alias === (model?.alias ?? "") ? {} : { alias: alias === "" ? null : alias }),
  ...(contextWindow === (model?.contextWindow ?? null) ? {} : { contextWindow }),
  ...(isSame(capabilities, model?.capabilities ?? []) ? {} : { capabilities: orCleared(capabilities) }),
  ...(isSame(efforts, model?.efforts ?? []) ? {} : { efforts: orCleared(efforts) }),
});

/** A model's own settings: the person's name for it, its window, what it can do and the effort levels it takes. */
export const ModelForm = ({ agent, connection, model, onDone }: Readonly<{ agent: AgentInfo; connection: AgentConnection; model: AgentModel | null; onDone: () => void }>) => {
  const { t, i18n } = useTranslation(NAMESPACES.agents);
  const { t: tCommon } = useTranslation(NAMESPACES.common);
  const { agents } = useAgents();
  const change = useAgentChange();
  const [id, setId] = useState(model?.id ?? "");
  const [alias, setAlias] = useState(model?.alias ?? "");
  const [tokens, setTokens] = useState<number | string>(model?.contextWindow ?? "");
  const [capabilities, setCapabilities] = useState<readonly string[]>(model?.capabilities ?? []);
  const [efforts, setEfforts] = useState<readonly string[]>(model?.efforts ?? []);
  /** The person has pressed Save, so what is missing is said beside its field from then on. */
  const [pressed, setPressed] = useState(false);
  const contextWindow = tokens === "" ? null : Number(tokens);
  const isWindowWrong = contextWindow !== null && !isWindow(contextWindow);
  const isListed = model === null && connection.models.some((each) => each.id === id.trim());
  const isIdRefused = model === null && refusalOf(change.failed) === AGENT_REFUSALS.modelId;
  const changes = changesOf(model, { alias: alias.trim(), contextWindow, capabilities, efforts });
  const isChanged = Object.keys(changes).length > 0;
  useTypedForm(isChanged || id !== (model?.id ?? ""));

  const idProblem = (): string | undefined => {
    if (isListed) return t("models.idListed");
    if (pressed && id.trim() === "") return t("models.idNeeded");
    return isIdRefused ? t(`refused.${AGENT_REFUSALS.modelId}`) : undefined;
  };
  const effortNote = (): string | undefined => {
    if (model !== null && model.carriedEffort !== null) return t("seat.effort.carried");
    const isTaken = agent.capabilities.chatEffort !== EFFORT_SUPPORT.none || agent.capabilities.shiftEffort !== EFFORT_SUPPORT.none;
    return isTaken ? undefined : t("seat.effort.none", { agent: agent.title });
  };
  const note = effortNote();
  const save = () => {
    setPressed(true);
    if (id.trim() === "" || isListed || isWindowWrong) return;
    if (model !== null && !isChanged) {
      onDone();
      return;
    }
    change.run(() => saveModel(agent.host, connection.id, id.trim(), changes), onDone);
  };
  return (
    <form onSubmit={(event) => { event.preventDefault(); save(); }} noValidate>
      <Stack gap="xs">
        {model === null && (
          <TextInput ref={startHere} label={t("models.id")} description={t("models.addHint", { agent: agent.title })} error={idProblem()} value={id} onChange={(event) => { setId(event.currentTarget.value); }} dir="ltr" />
        )}
        <TextInput ref={model === null ? undefined : startHere} label={t("models.alias")} maxLength={AGENT_TEXT_MAX} value={alias} onChange={(event) => { setAlias(event.currentTarget.value); }} />
        <NumberInput
          label={t("models.window")}
          error={pressed && isWindowWrong ? t("models.windowNeeded") : undefined}
          thousandSeparator={thousandsMark(i18n.language)}
          min={1}
          allowDecimal={false}
          allowNegative={false}
          clampBehavior="none"
          value={tokens}
          onChange={setTokens}
        />
        <WordsPick label={t("models.capabilities")} known={knownWords(agent, agents, (each) => each.capabilities)} value={capabilities} onChange={setCapabilities} />
        <WordsPick label={t("models.efforts")} description={note} known={knownWords(agent, agents, (each) => each.efforts)} value={efforts} onChange={setEfforts} disabled={note !== undefined} />
        <Group justify="flex-end" gap="xs">
          <Button size="xs" variant="default" onClick={onDone}>
            {tCommon("actions.cancel")}
          </Button>
          <Button size="xs" type="submit" loading={change.busy}>
            {t("models.save")}
          </Button>
        </Group>
        {change.failed !== null && !isIdRefused && <Failure cause={change.failed} />}
      </Stack>
    </form>
  );
};
