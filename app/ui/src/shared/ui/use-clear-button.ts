import type { InputClearButtonProps, SelectProps } from "@mantine/core";
import type { MouseEvent } from "react";
import { useTranslation } from "react-i18next";

/** Puts the focus back in the field a cross stands in: the cross goes with the choice it took off. */
const toItsField = ({ currentTarget }: MouseEvent<HTMLElement>): void => {
  const field = "input:not([type=hidden])";
  let around = currentTarget.parentElement;
  while (around !== null && around.querySelector(field) === null) around = around.parentElement;
  around?.querySelector<HTMLInputElement>(field)?.focus();
};

/**
 * The cross that takes a field's choice off again, within reach of the keyboard and named for a
 * screen reader by the field it stands in: one for each field, by the field's name.
 */
export const useClearButtons = (): ((name: string) => InputClearButtonProps) => {
  const { t } = useTranslation();
  return (name) => ({ tabIndex: 0, "aria-hidden": false, "aria-label": t("actions.clearOf", { name }), onClick: toItsField });
};

/** The cross of one field, named as the field is. */
export const useClearButton = ({ label, "aria-label": name = typeof label === "string" ? label : "" }: Pick<SelectProps, "label" | "aria-label">): InputClearButtonProps => useClearButtons()(name);
