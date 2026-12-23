import { NAMESPACES } from "@core/constants";
import { Button, Group, TextInput } from "@mantine/core";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useRuleWords } from "../rule-words";
import { type FieldProps, onEnter, wordsIn } from "./field";
import { ListLines } from "./ListLines";
import { TypedField } from "./TypedField";

/** What is wrong with a word for a list that holds `others`; null when it can stand in it. */
export const useWordCheck = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (word: string, others: readonly string[]): string | null => {
    if (word === "") return t("rules.list.needsWords");
    return others.includes(word) ? t("rules.list.already", { name: word }) : null;
  };
};

/** Adds a word of the person's own to a list. It stays in the field until it is on the list. */
export const AddWord = ({ label, others, disabled, onAdd }: Readonly<{ label: string; others: readonly string[]; disabled: boolean; onAdd: (word: string, added: () => void) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const check = useWordCheck();
  const [typed, setTyped] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const add = () => {
    const word = typed.trim();
    const found = check(word, others);
    setProblem(found);
    if (found === null) onAdd(word, () => { setTyped(""); });
  };
  return (
    <Group gap="xs" align="flex-start" wrap="nowrap">
      <TextInput
        aria-label={t("rules.list.newFor", { name: label })}
        placeholder={t("rules.list.new")}
        size="xs"
        style={{ flex: 1 }}
        value={typed}
        error={problem}
        readOnly={disabled}
        onChange={(event) => {
          setTyped(event.currentTarget.value);
          setProblem(null);
        }}
        onKeyDown={onEnter(add)}
      />
      <Button size="xs" variant="light" disabled={disabled} onClick={add}>
        {t("rules.list.add")}
      </Button>
    </Group>
  );
};

/** A list of the person's own words: each is changed in its line, and a new one is added below. */
export const WordList = ({ setting, label, disabled, onSave }: FieldProps) => {
  const { emptyOf } = useRuleWords();
  const check = useWordCheck();
  const words = wordsIn(setting.value);
  return (
    <ListLines
      label={label}
      items={words}
      nameOf={(word) => word}
      ordered={setting.ordered}
      empty={emptyOf(setting)}
      disabled={disabled}
      onChange={onSave}
      renderLine={(word, index) => (
        <TypedField
          label={word}
          start={word}
          width="100%"
          disabled={disabled}
          check={(typed) => check(typed.trim(), words.filter((_, at) => at !== index))}
          onSave={(typed) => { onSave(words.map((each, at) => (at === index ? typed.trim() : each))); }}
        />
      )}
    >
      <AddWord label={label} others={words} disabled={disabled} onAdd={(word, added) => { onSave([...words, word], added); }} />
    </ListLines>
  );
};
