import { NAMESPACES } from "@core/constants";
import { Select, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { useRuleWords } from "../rule-words";
import { type FieldProps, wordsIn } from "./field";
import { ListLines } from "./ListLines";
import { AddWord } from "./WordList";

/** A list of words picked from the ones Nightshift knows, and of the person's own where the setting takes them. */
export const PickList = ({ setting, label, disabled, onSave }: FieldProps) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const { choice, emptyOf } = useRuleWords();
  const words = wordsIn(setting.value);
  const nameOf = (word: string): string => choice(word, setting.name);
  const left = setting.choices.filter((word) => !words.includes(word));
  return (
    <ListLines label={label} items={words} nameOf={nameOf} ordered={setting.ordered} empty={emptyOf(setting)} disabled={disabled} onChange={onSave} renderLine={(word) => <Text size="sm">{nameOf(word)}</Text>}>
      {left.length > 0 && (
        <Select
          aria-label={t("rules.list.pickFor", { name: label })}
          placeholder={t("rules.list.pick")}
          size="xs"
          data={left.map((word) => ({ value: word, label: nameOf(word) }))}
          value={null}
          onChange={(word) => { if (word !== null) onSave([...words, word]); }}
          nothingFoundMessage={tCommon("states.noMatch")}
          searchable
          disabled={disabled}
        />
      )}
      {setting.open && <AddWord label={label} others={words} disabled={disabled} onAdd={(word, added) => { onSave([...words, word], added); }} />}
    </ListLines>
  );
};
