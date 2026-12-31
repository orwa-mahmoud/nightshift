import type { RuleSetting, RuleSettingChange } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, Select, Stack, Text } from "@mantine/core";
import { useHostName } from "@shared/agents/use-host-name";
import { useFailureText } from "@shared/api/failure";
import { useFormat } from "@shared/format";
import { Fold } from "@shared/ui/parts";
import { useMutation } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { textIn } from "./fields/field";
import { SaveNote } from "./fields/SaveNote";
import { TypedField } from "./fields/TypedField";
import { useRuleWords } from "./rule-words";
import { type SettingsPlace, useSetRuleSetting } from "./rules";
import { isSetAt, otherwiseOf } from "./settings-tree";
import classes from "./settings.module.css";

/** What opens the names of these settings. */
const ASKING = "toolDeny.";

/** Whether a setting is what one agent is answered when it wants to ask the person something. */
export const isAsking = ({ name }: RuleSetting): boolean => name.startsWith(ASKING);

/** The agent each question tool belongs to. */
const HOST_OF: Readonly<Record<string, string>> = { AskUserQuestion: "claude", request_user_input: "codex", AskQuestion: "cursor", ask_question: "antigravity" };

const MAY = "may";
const MAY_NOT = "mayNot";
type Choice = typeof MAY | typeof MAY_NOT;

/** No text lets an agent ask; any text is the answer it gets instead. */
const choiceOf = ({ value }: RuleSetting): Choice => (textIn(value) === "" ? MAY : MAY_NOT);

/** The same words once, with every setting that holds them. */
const byText = (answers: readonly RuleSetting[]): readonly (readonly [string, readonly RuleSetting[]])[] => {
  const held = new Map<string, readonly RuleSetting[]>();
  for (const answer of answers) held.set(textIn(answer.value), [...(held.get(textIn(answer.value)) ?? []), answer]);
  return [...held];
};

interface Props {
  readonly projectId: string;
  readonly place: SettingsPlace;
  /** What each agent is answered. */
  readonly answers: readonly RuleSetting[];
  readonly ended: boolean;
}

/** Whether the agents may ask the person something while a shift runs: said once while it is the same for all of them, and for each where it is not. What an agent is told instead of an answer opens below. */
export const AskingRow = ({ projectId, place, answers, ended }: Props) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const failure = useFailureText();
  const { words } = useRuleWords();
  const { mutateAsync } = useSetRuleSetting(projectId, place);
  const change = useMutation({
    // One after the other: each writes the same file.
    mutationFn: async (changes: readonly RuleSettingChange[]) => {
      for (const each of changes) await mutateAsync(each);
    },
  });
  const [isApart, setIsApart] = useState(false);
  const hostName = useHostName();
  const nameOf = ({ name }: RuleSetting): string => {
    const host = HOST_OF[name.slice(ASKING.length)];
    return host === undefined ? (words(name, undefined)?.name ?? name) : hostName(host);
  };
  const texts = byText(answers);
  const isSame = texts.length === 1;
  /** The agents that share an answer in one line, or each in its own. */
  const lines = isApart ? answers.map((answer) => [answer]) : texts.map(([, held]) => held);
  const otherwise = (answer: RuleSetting): unknown => otherwiseOf(answer, place.kind);
  const setHere = answers.filter((answer) => isSetAt(answer, place.kind));
  const canChange = !ended && answers.every(({ changeable }) => changeable);
  const shipped = textIn(answers.find(({ builtIn }) => textIn(builtIn) !== "")?.builtIn);

  const choose = (chosen: readonly RuleSetting[], choice: Choice) => {
    change.mutate(chosen.filter((answer) => choiceOf(answer) !== choice).map((answer): RuleSettingChange => {
      if (choiceOf({ ...answer, value: otherwise(answer) }) === choice) return { name: answer.name, reset: true };
      return { name: answer.name, value: choice === MAY ? "" : textIn(answer.builtIn) || shipped };
    }));
  };
  /** What happens with a question, in a sentence. */
  const outcomeOf = (chosen: readonly RuleSetting[]): string => {
    if (chosen.every((answer) => choiceOf(answer) === MAY)) return t("rules.asking.waits");
    return t(chosen.every(({ value, builtIn }) => textIn(value) === textIn(builtIn)) ? "rules.asking.goesOn" : "rules.asking.ownAnswer");
  };
  const valueOf = (chosen: readonly RuleSetting[], label: string) => {
    const [one] = chosen;
    if (one === undefined) return null;
    return (
      <Stack gap={4}>
        {canChange ? (
          <Select aria-label={label} size="xs" data={[MAY_NOT, MAY].map((value) => ({ value, label: t(`rules.asking.${value as Choice}`) }))} value={choiceOf(one)} allowDeselect={false} disabled={change.isPending} onChange={(value) => { if (value !== null) choose(chosen, value as Choice); }} />
        ) : (
          <Text size="sm" fw={500} data-testid="setting-value">{t(`rules.asking.${choiceOf(one)}`)}</Text>
        )}
        <Text size="xs" c="dimmed">{outcomeOf(chosen)}</Text>
      </Stack>
    );
  };
  const told = texts.filter(([text]) => text !== "");
  const isTogether = isSame && !isApart;
  return (
    <Stack gap="xs" data-setting data-testid="rule-setting" data-name="toolDeny" data-differs={answers.some(({ differs }) => differs)}>
      <div className={classes.row}>
        <Stack gap={2}>
          <Text size="sm" fw={500}>{t("rules.asking.name")}</Text>
          <Text size="xs" c="dimmed">{t("rules.asking.hint")}</Text>
          {answers.some(({ differs }) => differs) && (
            <Badge size="xs" variant="light" color="orange">{t("rules.differs")}</Badge>
          )}
        </Stack>
        <Stack gap={4} align="stretch">
          {isTogether && valueOf(answers, t("rules.asking.name"))}
          {canChange && (
            <Group gap={4}>
              {lines.length < answers.length || isApart ? (
                <Button size="compact-xs" variant="subtle" aria-expanded={isApart} onClick={() => { setIsApart(!isApart); }}>
                  {t(isApart ? "rules.asking.together" : "rules.asking.apart")}
                </Button>
              ) : null}
              {setHere.length > 0 && (
                <Button size="compact-xs" variant="subtle" disabled={change.isPending} onClick={() => { change.mutate(setHere.map(({ name }) => ({ name, reset: true }))); }}>
                  {t(place.kind === "project" ? "rules.useDefault" : "rules.useProject")}
                </Button>
              )}
            </Group>
          )}
        </Stack>
      </div>
      {!isTogether && (
        <div className={classes.under}>
          {lines.map((held) => {
            const named = format.names(held.map(nameOf));
            return (
              <div key={held[0]?.name} className={classes.row} data-testid="asking-agents">
                <Text size="sm">{named}</Text>
                {valueOf(held, named)}
              </div>
            );
          })}
        </div>
      )}
      {told.length > 0 && (
        <Fold title={t("rules.asking.told")}>
          {told.map(([text, held]) => {
            const named = format.names(held.map(nameOf));
            return (
              <Stack key={held[0]?.name} gap={4}>
                {told.length < texts.length || told.length > 1 ? <Text size="xs" fw={500}>{named}</Text> : null}
                {canChange ? (
                  <TypedField label={t("rules.asking.toldTo", { agents: named })} start={text} long width="100%" disabled={change.isPending} check={(typed) => (typed.trim() === "" ? t("rules.list.needsWords") : null)} onSave={(typed) => { change.mutate(held.map(({ name }) => ({ name, value: typed }))); }} />
                ) : (
                  <Text size="sm" dir="auto" className={classes.message}>{text}</Text>
                )}
              </Stack>
            );
          })}
        </Fold>
      )}
      <SaveNote isSaved={change.isSuccess} refusal={change.error === null ? null : failure(change.error)} />
    </Stack>
  );
};
