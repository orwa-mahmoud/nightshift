import type { RuleSetting, RuleSettingField } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, NumberInput, Paper, Select, Stack, Text, TextInput } from "@mantine/core";
import { useReturnFocus } from "@shared/hooks/use-return-focus";
import { withKeys } from "@shared/ui/keys";
import { useClearButton } from "@shared/ui/use-clear-button";
import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useRuleWords } from "../rule-words";
import { blockOf, entriesIn, type Entry, entryOf, fieldIn } from "./entries";
import type { FieldProps } from "./field";
import { ListLines } from "./ListLines";
import { useWordCheck } from "./WordList";

const FIELD_WIDTH = 200;
/** The place of an entry's name among the problems of its fields, which no field's name can be. */
const NAME = "";

type Texts = Readonly<Record<string, string>>;

/** What is wrong with what was typed in a field; null when it can be sent. */
const useFieldCheck = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  return ({ kind, minimum, required }: RuleSettingField, typed: string): string | null => {
    if (typed === "") return required ? t("rules.list.needsWords") : null;
    if (kind !== "number") return null;
    const least = minimum ?? 0;
    return Number.isInteger(Number(typed)) && Number(typed) >= least ? null : t("rules.needsNumber", { min: least });
  };
};

/** One field of an entry, by its kind. */
const EntryField = ({ setting, field, typed, problem, disabled, onChange }: Readonly<{ setting: string; field: RuleSettingField; typed: string; problem: string | null; disabled: boolean; onChange: (typed: string) => void }>) => {
  const { choice, field: wordsOf } = useRuleWords();
  const said = wordsOf(setting, field.name);
  const clearButtonProps = useClearButton({ label: said?.name ?? field.name });
  const input = { label: said?.name ?? field.name, description: said?.hint ?? field.description, error: problem, size: "xs", w: FIELD_WIDTH, withAsterisk: field.required, disabled } as const;
  if (field.kind === "choice") {
    return <Select {...input} data={field.choices.map((value) => ({ value, label: choice(value, setting) }))} value={typed === "" ? null : typed} onChange={(value) => { onChange(value ?? ""); }} allowDeselect={!field.required} clearable={!field.required} clearButtonProps={clearButtonProps} />;
  }
  if (field.kind === "number") return <NumberInput {...input} allowDecimal={false} clampBehavior="none" value={typed} onChange={(value) => { onChange(String(value)); }} />;
  return <TextInput {...input} value={typed} onChange={(event) => { onChange(event.currentTarget.value); }} />;
};

interface FormProps {
  readonly setting: RuleSetting;
  /** The entry being changed; a new one when it is left out. */
  readonly entry?: Entry | undefined;
  /** The names the block's other entries have. */
  readonly others: readonly string[];
  readonly disabled: boolean;
  readonly onSave: (entry: Entry) => void;
  readonly onCancel: () => void;
}

/** The fields of one entry, sent together with its button. */
const EntryForm = ({ setting, entry, others, disabled, onSave, onCancel }: FormProps) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const isNamed = setting.kind === "entries";
  const checkName = useWordCheck();
  const checkField = useFieldCheck();
  const [name, setName] = useState(entry?.name ?? "");
  const [typed, setTyped] = useState<Texts>(() => Object.fromEntries(setting.fields.map((field) => [field.name, fieldIn(entry?.value, field.name)])));
  const [problems, setProblems] = useState<Readonly<Record<string, string | null>>>({});
  const save = () => {
    const found: Record<string, string | null> = Object.fromEntries(setting.fields.map((field) => [field.name, checkField(field, (typed[field.name] ?? "").trim())]));
    if (isNamed) found[NAME] = checkName(name.trim(), others);
    setProblems(found);
    if (Object.values(found).every((problem) => problem === null)) onSave({ name: isNamed ? name.trim() : null, value: entryOf(setting.fields, typed) });
  };
  return (
    <Paper withBorder p="xs" data-testid="setting-entry-form">
      <Stack gap="xs">
        <Group gap="xs" align="flex-start">
          {isNamed && <TextInput label={t("rules.list.name")} description={t("rules.list.nameHint")} size="xs" w={FIELD_WIDTH} withAsterisk value={name} error={problems[NAME]} disabled={disabled} onChange={(event) => { setName(event.currentTarget.value); }} />}
          {setting.fields.map((field) => (
            <EntryField key={field.name} setting={setting.name} field={field} typed={typed[field.name] ?? ""} problem={problems[field.name] ?? null} disabled={disabled} onChange={(next) => { setTyped((current) => ({ ...current, [field.name]: next })); }} />
          ))}
        </Group>
        <Group gap="xs" justify="flex-end">
          <Button size="compact-sm" variant="default" onClick={onCancel}>
            {tCommon("actions.cancel")}
          </Button>
          <Button size="compact-sm" disabled={disabled} onClick={save}>
            {tCommon("actions.save")}
          </Button>
        </Group>
      </Stack>
    </Paper>
  );
};

/** An entry in one line: its name, and what each of its fields holds. */
export const useEntryLine = (setting: Pick<RuleSetting, "name" | "fields">) => {
  const { choice, field: wordsOf } = useRuleWords();
  return ({ name, value }: Entry): string => {
    const held = setting.fields.flatMap((field) => {
      const said = fieldIn(value, field.name);
      return said === "" ? [] : [`${wordsOf(setting.name, field.name)?.name ?? field.name}: ${field.kind === "choice" ? choice(said, setting.name) : said}`];
    });
    return [...(name === null ? [] : [name]), ...held].join(" · ");
  };
};

/** A list of rows, or a block of entries each under its name: one is written with its fields, and stands in one line. */
export const EntryList = ({ setting, label, disabled, onSave }: FieldProps) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { emptyOf } = useRuleWords();
  const lineOf = useEntryLine(setting);
  const entries = entriesIn(setting);
  const lines = withKeys(entries, lineOf);
  /** The entry being written: one by its line's key, so it stays the one open when the list changes around it, or a new one. */
  const [open, setOpen] = useState<{ readonly line: string | null } | null>(null);
  const add = useRef<HTMLButtonElement>(null);
  useReturnFocus(open !== null, () => add.current);
  const send = (next: readonly Entry[], saved?: () => void) => { onSave(blockOf(setting.kind, next), saved); };
  const isOpen = (at: number): boolean => open !== null && open.line === lines[at]?.key;
  const form = (at: number) => (
    <EntryForm
      setting={setting}
      entry={entries[at]}
      others={entries.flatMap((each, index) => (index === at || each.name === null ? [] : [each.name]))}
      disabled={disabled}
      onSave={(entry) => { send(at === entries.length ? [...entries, entry] : entries.map((each, index) => (index === at ? entry : each)), () => { setOpen(null); }); }}
      onCancel={() => { setOpen(null); }}
    />
  );
  return (
    <ListLines
      label={label}
      items={entries}
      nameOf={lineOf}
      ordered={setting.ordered}
      empty={emptyOf(setting)}
      disabled={disabled}
      onChange={(next) => {
        setOpen(null);
        send(next);
      }}
      renderLine={(entry, index) => (
        <Stack gap={4}>
          <Group gap="xs" wrap="nowrap" justify="space-between" align="flex-start">
            <Text size="sm" style={{ overflowWrap: "anywhere" }}>
              {lineOf(entry)}
            </Text>
            <Button size="compact-xs" variant="subtle" style={{ flex: "none" }} aria-label={t("rules.list.changeOne", { name: lineOf(entry) })} aria-expanded={isOpen(index)} disabled={disabled} onClick={() => { setOpen({ line: lines[index]?.key ?? null }); }}>
              {t("rules.list.change")}
            </Button>
          </Group>
          {isOpen(index) && form(index)}
        </Stack>
      )}
    >
      {open?.line === null ? (
        form(entries.length)
      ) : (
        <Button ref={add} size="xs" variant="light" style={{ alignSelf: "flex-start" }} disabled={disabled} onClick={() => { setOpen({ line: null }); }}>
          {t("rules.list.add")}
        </Button>
      )}
    </ListLines>
  );
};
