import { TextInput } from "@mantine/core";

/** Whether what was typed is `name`; a disk may write an accented letter in two parts, and a keyboard in one. */
export const isNameOf = (typed: string, name: string): boolean => typed.trim().normalize() === name.trim().normalize();

/** The field a person types a name into before what cannot be taken back is done. */
export const TypedName = ({ label, value, onChange }: Readonly<{ label: string; value: string; onChange: (value: string) => void }>) => (
  <TextInput label={label} required autoComplete="off" dir="auto" value={value} onChange={(event) => { onChange(event.currentTarget.value); }} />
);
