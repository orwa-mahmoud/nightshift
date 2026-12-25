import { NAMESPACES } from "@core/constants";
import { NumberInput } from "@mantine/core";
import { useState } from "react";
import { useTranslation } from "react-i18next";

/** The least a count can be; an empty input sets none. */
export const FEWEST = 1;

/** A count from its input: a whole number, one at the least as the input itself shows it once left, or null for an empty input. Undefined while the text is no whole number. */
const wholeNumberOf = (value: string | number): number | null | undefined => {
  if (value === "") return null;
  const number = typeof value === "number" ? value : Number(value);
  return Number.isInteger(number) ? Math.max(FEWEST, number) : undefined;
};

/** A count of tokens the owner sets, sent when the input is left; empty sends none. */
export const TokensField = ({ label, description, value, onChange }: Readonly<{ label: string; description: string; value: number | null | undefined; onChange: (tokens: number | null) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [text, setText] = useState<string | number>(value ?? "");
  const commit = () => {
    const tokens = wholeNumberOf(text);
    if (tokens === undefined || tokens === (value ?? null) || (tokens === null && value === undefined)) return;
    onChange(tokens);
  };
  return (
    <NumberInput
      label={label}
      description={description}
      placeholder={t("council.settings.notSet")}
      value={text}
      onChange={setText}
      onBlur={commit}
      onKeyDown={(event) => { if (event.key === "Enter") commit(); }}
      min={FEWEST}
      allowDecimal={false}
      allowNegative={false}
      thousandSeparator
    />
  );
};

/** How many participants other than the editor read an edit back, sent when the input is left; one left empty shows the count in force again. */
export const CountField = ({ label, value, onChange }: Readonly<{ label: string; value: number | null; onChange: (count: number) => void }>) => {
  const [text, setText] = useState<string | number>(value ?? "");
  const commit = () => {
    const count = wholeNumberOf(text);
    if (count === null) setText(value ?? "");
    if (count === undefined || count === null || count === value) return;
    onChange(count);
  };
  return <NumberInput label={label} value={text} onChange={setText} onBlur={commit} onKeyDown={(event) => { if (event.key === "Enter") commit(); }} min={FEWEST} allowDecimal={false} allowNegative={false} />;
};
