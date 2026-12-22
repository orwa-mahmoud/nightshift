import { TextInput } from "@mantine/core";
import { IconSearch } from "@tabler/icons-react";

/** How many entries a list holds before a field that finds one among them is of use. */
const FOUND_FROM = 8;

/** Narrows a long list by the words typed in it; beside a short list there is no field. */
export const FindField = ({ label, count, value, onChange }: Readonly<{ label: string; /** How many the whole list holds. */ count: number; value: string; onChange: (value: string) => void }>) =>
  count <= FOUND_FROM && value === "" ? null : (
    <TextInput
      size="xs"
      type="search"
      aria-label={label}
      placeholder={label}
      leftSection={<IconSearch size={14} />}
      value={value}
      onChange={(event) => { onChange(event.currentTarget.value); }}
      // The list is narrowed as it is typed; Enter never sends a form the list stands in.
      onKeyDown={(event) => { if (event.key === "Enter") event.preventDefault(); }}
      dir="auto"
    />
  );

/** Whether any of `texts` holds what is sought in a list. */
export const isFound = (sought: string, texts: readonly string[]): boolean => {
  const words = sought.trim().toLowerCase();
  return texts.some((text) => text.toLowerCase().includes(words));
};
