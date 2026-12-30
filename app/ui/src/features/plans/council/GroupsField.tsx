import { NAMESPACES } from "@core/constants";
import { MultiSelect } from "@mantine/core";
import { type CSSProperties, useState } from "react";
import { useTranslation } from "react-i18next";

/** The line that makes a group of what is typed; a group's own name never starts with a space. */
const NEW_GROUP = " new";

/**
 * The groups somebody is in: one the council already has is picked from the list, and a name nobody
 * has yet is a line of its own, so a misspelled group is never taken for a new one. The field empties
 * when it is left, so a name typed there and not picked is said.
 */
export const GroupsField = ({ groups, value, onChange, style, "aria-label": ariaLabel }: Readonly<{
  /** The groups the council already has. */
  groups: readonly string[];
  value: readonly string[];
  onChange: (groups: string[]) => void;
  style?: CSSProperties;
  "aria-label": string;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [typed, setTyped] = useState("");
  const [left, setLeft] = useState("");
  const name = typed.trim();
  const known = [...new Set([...groups, ...value])];
  const isNew = name !== "" && !known.some((group) => group.toLowerCase() === name.toLowerCase());
  return (
    <MultiSelect
      label={t("council.seat.groups")}
      description={t("council.seat.groupsHint")}
      aria-label={ariaLabel}
      {...(value.length === 0 ? { placeholder: t("council.seat.groupsPlaceholder") } : {})}
      data={[...known.map((group) => ({ value: group, label: group })), ...(isNew ? [{ value: NEW_GROUP, label: t("council.seat.newGroup", { name }) }] : [])]}
      value={[...value]}
      onChange={(next) => {
        setLeft("");
        onChange(next.map((group) => (group === NEW_GROUP ? name : group)));
      }}
      searchable
      searchValue={typed}
      onSearchChange={setTyped}
      onBlur={() => { setLeft(name); }}
      nothingFoundMessage={t("council.seat.groupsNone")}
      error={left === "" ? undefined : t("council.seat.groupLeft", { name: left })}
      {...(style === undefined ? {} : { style })}
    />
  );
};
