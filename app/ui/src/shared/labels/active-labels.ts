import type { LabelsResponse } from "@contracts/drafts";
import { useTranslation } from "react-i18next";
import { useFormat } from "../format";
import { type ActiveFilter, activeWhen } from "../table/active-filters";
import { type LabelFilter, labelName, NOT_SET } from "./use-labels";

/** The priorities and the tags a list is narrowed to now, each kind as one filter that can be let go of. */
export const useActiveLabels = (labels: LabelsResponse, filter: LabelFilter, onChange: (filter: LabelFilter) => void): readonly ActiveFilter[] => {
  const { t } = useTranslation();
  const format = useFormat();
  const kind = (id: keyof LabelFilter, name: string) =>
    activeWhen(filter[id].length > 0, () => ({
      id,
      name,
      value: format.names(filter[id].map((key) => (key === NOT_SET ? t("labels.notSet") : labelName(labels[id], key)))),
      remove: () => { onChange({ ...filter, [id]: [] }); },
    }));
  return [...kind("priorities", t("labels.priority")), ...kind("tags", t("labels.tags"))];
};
