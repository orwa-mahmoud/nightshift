import type { InputClearButtonProps, SelectProps } from "@mantine/core";
import { useTranslation } from "react-i18next";

/**
 * The cross that takes a field's choice off again, within reach of the keyboard and named for a
 * screen reader by the field it stands in.
 */
export const useClearButton = ({ label, "aria-label": name = typeof label === "string" ? label : "" }: Pick<SelectProps, "label" | "aria-label">): InputClearButtonProps => {
  const { t } = useTranslation();
  return { tabIndex: 0, "aria-hidden": false, "aria-label": t("actions.clearOf", { name }) };
};
