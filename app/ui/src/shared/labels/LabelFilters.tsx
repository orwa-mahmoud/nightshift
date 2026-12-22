import type { LabelsResponse } from "@contracts/drafts";
import { MultiSelect } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { IN_POPOVER } from "../ui/in-popover";
import { useClearButtons } from "../ui/use-clear-button";
import { type Labelled, type LabelFilter, labelChoices, NOT_SET } from "./use-labels";

/** Narrows a list to some priorities and some tags, the records that carry none among them, from its filter popover. A label a record still carries is offered even when its catalog let it go. */
export const LabelFilters = ({ labels, records, filter, onChange }: Readonly<{ labels: LabelsResponse; records: readonly Labelled[]; filter: LabelFilter; onChange: (filter: LabelFilter) => void }>) => {
  const { t } = useTranslation();
  const clearButton = useClearButtons();
  const carried = { priorities: records.flatMap((record) => record.priority ?? []), tags: records.flatMap((record) => record.tags) };
  const pick = (name: "priorities" | "tags") => (
    <MultiSelect
      label={t(`labels.${name}`)}
      placeholder={filter[name].length === 0 ? t("labels.any") : ""}
      data={[...labelChoices(labels[name], [...carried[name], ...filter[name]]), { value: NOT_SET, label: t("labels.notSet") }]}
      value={[...filter[name]]}
      onChange={(keys) => { onChange({ ...filter, [name]: keys }); }}
      nothingFoundMessage={t("states.noMatch")}
      clearable
      clearButtonProps={clearButton(t(`labels.${name}`))}
      searchable
      comboboxProps={IN_POPOVER}
    />
  );
  return (
    <>
      {pick("priorities")}
      {pick("tags")}
    </>
  );
};
