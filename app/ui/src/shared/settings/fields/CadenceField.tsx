import { NAMESPACES } from "@core/constants";
import { Group, Select } from "@mantine/core";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { type FieldProps, textIn } from "./field";
import { TypedField } from "./TypedField";

/** The setting that says how often the checks run, in the words the rules file takes: a number and what it counts. */
export const CADENCE_SETTING = "shift.verificationEvery";

const UNITS = ["items", "minutes", "hours"] as const;
type Unit = (typeof UNITS)[number];
const SAID = /^(\d+) (item|minute|hour)s?$/;

/** The number and the unit a cadence names; no number for one that names none. */
export const cadenceOf = (value: string): { readonly count: string; readonly unit: Unit } => {
  const [, count = "", word] = SAID.exec(value) ?? [];
  return { count, unit: UNITS.find((unit) => unit === `${word ?? ""}s`) ?? "items" };
};

/** How often the checks run: a number, and whether it counts items, minutes or hours. No number leaves it to the plan's own words. */
export const CadenceField = ({ setting, label, disabled, onSave }: FieldProps) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { count, unit } = cadenceOf(textIn(setting.value));
  /** The unit picked while there is no number to save it with. */
  const [picked, setPicked] = useState<Unit | null>(null);
  const counted = count === "" && picked !== null ? picked : unit;
  const check = (typed: string): string | null => (typed === "" || (Number.isInteger(Number(typed)) && Number(typed) >= 1) ? null : t("rules.needsNumber", { min: 1 }));
  return (
    <Group gap="xs" wrap="nowrap" align="flex-start">
      <TypedField label={label} start={count} number width={90} disabled={disabled} check={check} onSave={(typed) => { onSave(typed === "" ? "" : `${typed} ${counted}`); }} />
      <Select
        aria-label={t("rules.cadence.unit")}
        size="xs"
        w={120}
        data={UNITS.map((value) => ({ value, label: t(`rules.cadence.${value}`) }))}
        value={counted}
        onChange={(value) => {
          const next = UNITS.find((each) => each === value);
          if (next === undefined) return;
          if (count === "") setPicked(next);
          else onSave(`${count} ${next}`);
        }}
        allowDeselect={false}
        disabled={disabled}
      />
    </Group>
  );
};
