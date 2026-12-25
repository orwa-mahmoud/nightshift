import { thousandsMark } from "@core/format";
import { NumberInput, type NumberInputProps, TextInput, type TextInputProps } from "@mantine/core";
import { errorCodeOf } from "@shared/api/client";
import { isComposing } from "@shared/hooks/composing";
import { type SavedNumber, useSavedNumber } from "@shared/hooks/use-saved-number";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";

/** The widest a number's box is: its value is short, and what it says under it needs the whole column. */
const NUMBER_WIDTH = 160;

type SettingNumberProps<Value extends number | null> = SavedNumber<Value> &
  Readonly<Pick<NumberInputProps, "min" | "max" | "step" | "suffix" | "placeholder" | "decimalScale" | "allowDecimal">> & {
    readonly labelId: string;
    /** What to type, said under a number the setting does not take. */
    readonly needs: string;
  };

/** A setting's number: saved when its box is left or Enter is pressed, so a half-typed one never goes out. */
export const SettingNumber = <Value extends number | null>({ labelId, needs, value, saving, takes, onSave, ...props }: SettingNumberProps<Value>) => {
  const { i18n } = useTranslation();
  const { typed, refused, type, save, leave } = useSavedNumber({ value, saving, takes, onSave });
  return (
    <NumberInput
      thousandSeparator={thousandsMark(i18n.language)}
      clampBehavior="none"
      allowNegative={false}
      styles={{ wrapper: { maxWidth: NUMBER_WIDTH } }}
      {...props}
      aria-labelledby={labelId}
      value={typed}
      error={refused ? needs : undefined}
      onChange={type}
      onBlur={leave}
      onKeyDown={(event) => { if (event.key === "Enter") save(); }}
    />
  );
};

/** A text box that saves when it is left or Enter is pressed; Enter that only picks a word while one is being composed does not. */
export const SavingTextInput = ({ onSave, ...props }: Readonly<Omit<TextInputProps, "onBlur" | "onKeyDown"> & { onSave: () => void }>) => (
  <TextInput {...props} onBlur={onSave} onKeyDown={(event) => { if (event.key === "Enter" && !isComposing(event.nativeEvent)) onSave(); }} />
);

/** Why saving a setting failed, in the person's words; nothing while it has not. */
export const SaveProblem = ({ error }: Readonly<{ error: unknown }>) => {
  const { t } = useTranslation();
  return error === null ? null : <StateView state={{ kind: "failed", message: t(`errors.${errorCodeOf(error)}`) }} />;
};
