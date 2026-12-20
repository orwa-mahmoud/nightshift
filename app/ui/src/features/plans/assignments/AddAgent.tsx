import type { Assignment } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Select } from "@mantine/core";
import type { ModelChoice } from "@shared/agents/use-agents";
import { useTranslation } from "react-i18next";
import { seatOfChoice } from "../api";

/** Adds an agent to a list of them: picking its model adds it, and its character and skills are chosen on its own row. */
export const AddAgent = ({ label, choices, disabled, onAdd }: Readonly<{ label: string; choices: readonly ModelChoice[]; disabled: boolean; onAdd: (said: Assignment) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <Select size="xs" maw={320} aria-label={label} placeholder={label} nothingFoundMessage={t("agents.noneOffered")} data={[...choices]} value={null} onChange={(value) => { if (value !== null) onAdd(seatOfChoice(value)); }} searchable disabled={disabled} comboboxProps={{ withinPortal: false }} />
  );
};
