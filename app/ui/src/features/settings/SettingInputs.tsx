import { thousandsMark } from "@core/format";
import { NumberInput, type NumberInputProps, TextInput, type TextInputProps } from "@mantine/core";
import { errorCodeOf } from "@shared/api/client";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";

/** A number box that saves when it is left or Enter is pressed, so a half-typed value never goes out. */
export const SavingNumberInput = ({ onSave, ...props }: Readonly<Omit<NumberInputProps, "onBlur" | "onKeyDown"> & { onSave: () => void }>) => {
  const { i18n } = useTranslation();
  return <NumberInput thousandSeparator={thousandsMark(i18n.language)} {...props} onBlur={onSave} onKeyDown={(event) => { if (event.key === "Enter") onSave(); }} />;
};

/** A text box that saves when it is left or Enter is pressed; Enter that only picks a word while one is being composed does not. */
export const SavingTextInput = ({ onSave, ...props }: Readonly<Omit<TextInputProps, "onBlur" | "onKeyDown"> & { onSave: () => void }>) => (
  <TextInput {...props} onBlur={onSave} onKeyDown={(event) => { if (event.key === "Enter" && !event.nativeEvent.isComposing) onSave(); }} />
);

/** Why saving a setting failed, in the person's words; nothing while it has not. */
export const SaveProblem = ({ error }: Readonly<{ error: unknown }>) => {
  const { t } = useTranslation();
  return error === null ? null : <StateView state={{ kind: "failed", message: t(`errors.${errorCodeOf(error)}`) }} />;
};
