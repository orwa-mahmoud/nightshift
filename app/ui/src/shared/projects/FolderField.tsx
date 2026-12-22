import { Stack, TextInput } from "@mantine/core";
import type { FolderCheck } from "./folder-check";
import { WholePath } from "./WholePath";

interface Props {
  readonly label: string;
  readonly hint: string;
  readonly value: string;
  /** What the folder in the field comes to. */
  readonly check: Pick<FolderCheck, "place" | "problem">;
  /** The folder that is used when the field is empty. */
  readonly placeholder?: string;
  readonly required?: boolean;
  readonly autoFocus?: boolean;
  readonly onChange: (value: string) => void;
}

/** A field for a records folder: a name or a path, with the whole path it stands for under it, or why it cannot be used. */
export const FolderField = ({ label, hint, value, check, placeholder, required = false, autoFocus = false, onChange }: Readonly<Props>) => (
  <Stack gap={4}>
    <TextInput
      label={label}
      description={hint}
      dir="ltr"
      withAsterisk={required}
      aria-required={required}
      value={value}
      error={check.problem}
      onChange={(event) => { onChange(event.currentTarget.value); }}
      {...(placeholder === undefined ? {} : { placeholder })}
      {...(autoFocus ? { "data-autofocus": true } : {})}
    />
    {check.problem === null && check.place !== null && <WholePath path={check.place} />}
  </Stack>
);
