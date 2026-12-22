import { NAMESPACES } from "@core/constants";
import { ColorInput, NumberInput, Select, TextInput, useMantineTheme } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { type Choice, withSaved } from "../ui/choices";
import { useClearButton } from "../ui/use-clear-button";
import { CHECK_FACTS, choicesOf, COLOUR_FACT, isCheckFact, useFactWords } from "./words";

/** The colours offered for a label; any other can be picked. */
const COLOURS = ["#fa5252", "#fd7e14", "#fab005", "#40c057", "#12b886", "#15aabf", "#228be6", "#4c6ef5", "#7950f2", "#be4bdb", "#e64980", "#868e96"];

interface Props {
  readonly name: string;
  readonly value: string;
  /** What the entry holds now, which stays in the list of choices when it is not among them. */
  readonly saved: string;
  /** What the fact is picked from, when the page knows more than the words of its kind. */
  readonly options: readonly Choice[] | null;
  readonly error?: string | undefined;
  readonly onChange: (value: string) => void;
}

/** The field of one fact of an entry: a colour, a number, a choice, or the name of a file. */
export const FactField = ({ name, value, saved, options, error, onChange }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const words = useFactWords();
  const theme = useMantineTheme();
  const label = words.name(name);
  const clearButtonProps = useClearButton({ label });
  if (name === COLOUR_FACT) {
    return <ColorInput label={label} description={t("factHelp.color")} value={theme.colors[value]?.[6] ?? value} onChange={onChange} format="hex" swatches={COLOURS} swatchesPerRow={6} />;
  }
  if (name === CHECK_FACTS.least) {
    return <NumberInput label={label} description={t("factHelp.min")} value={value} onChange={(next) => { onChange(String(next)); }} min={1} allowDecimal={false} allowNegative={false} error={error} />;
  }
  const choices = options ?? choicesOf(name)?.map((choice) => ({ value: choice, label: words.value(choice) })) ?? null;
  if (choices === null) {
    return <TextInput label={label} description={name === CHECK_FACTS.files ? t("factHelp.files") : undefined} value={value} onChange={(event) => { onChange(event.currentTarget.value); }} dir="ltr" error={error} />;
  }
  return (
    <Select
      label={label}
      value={value === "" ? null : value}
      onChange={(next) => { onChange(next ?? ""); }}
      data={withSaved(choices, [saved], (gone) => t("form.notOffered", { value: gone }))}
      placeholder={t("form.choose")}
      // Only a check can be left out; any other fact is one the entry must have.
      clearable={isCheckFact(name)}
      clearButtonProps={clearButtonProps}
      allowDeselect={false}
      searchable={options !== null}
      error={error}
    />
  );
};
