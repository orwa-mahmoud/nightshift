import type { CatalogEntry } from "@contracts/catalogs";
import { MultiSelect, Stack, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { StateView } from "../ui/StateView";
import { useCatalogs } from "./api";
import type { CatalogName } from "./words";

/** The outermost folder of an entry's key. */
const folderOf = (key: string): string => key.split("/")[0] ?? key;

/** The entry `key` is a part of, such as the kind of evidence a sample belongs to; undefined for one that stands alone. */
const wholeOf = (entries: readonly CatalogEntry[], key: string): CatalogEntry | undefined => entries.find((entry) => entry.key === key.slice(0, Math.max(0, key.lastIndexOf("/"))));

/** The entries of one of a project's catalogs, and the name of each by its key, after the one it is a part of; the key itself for one the catalog no longer holds. */
export const useCatalogEntries = (projectId: string, name: CatalogName) => {
  const catalogs = useCatalogs(projectId);
  const catalog = catalogs.data?.catalogs.find((each) => each.name === name);
  const entries = catalog?.entries ?? [];
  const titleOf = (key: string): string => {
    const title = entries.find((entry) => entry.key === key)?.title ?? key;
    const whole = wholeOf(entries, key);
    return whole === undefined ? title : `${whole.title}: ${title}`;
  };
  return { catalogs, groups: catalog?.groups ?? [], entries, titleOf };
};

/**
 * Entries of one of a project's catalogs, for the person to pick one or more: each group under its
 * title, each entry with what it is for. One that was picked before and is hidden or gone since
 * stays until it is taken out.
 */
export const CatalogPicks = ({ projectId, catalog, label, placeholder, unread, picked, aboutOf, required = false, disabled = false, autoFocus = false, onPicked }: Readonly<{
  projectId: string;
  catalog: CatalogName;
  label: string;
  /** Shown while nothing is picked. */
  placeholder: string;
  /** What to say when the catalog cannot be read. */
  unread: string;
  /** The keys picked. */
  picked: readonly string[];
  /** What an entry is for, under its title. */
  aboutOf: (entry: CatalogEntry) => string;
  required?: boolean;
  disabled?: boolean;
  autoFocus?: boolean;
  onPicked: (keys: readonly string[], entries: readonly CatalogEntry[]) => void;
}>) => {
  const { t: tCommon } = useTranslation();
  const { catalogs, groups, entries, titleOf } = useCatalogEntries(projectId, catalog);
  if (catalogs.isError) return <StateView state={{ kind: "failed", message: unread, onRetry: () => void catalogs.refetch() }} />;
  const offered = entries.filter((entry) => entry.hiddenFor.length === 0);
  const entryAt = new Map(entries.map((entry) => [entry.key, entry]));
  const itemsOf = (belongs: (key: string) => boolean) => offered.filter((entry) => belongs(entry.key)).map((entry) => ({ value: entry.key, label: titleOf(entry.key) }));
  const kept = picked.filter((key) => !offered.some((entry) => entry.key === key)).map((key) => ({ value: key, label: titleOf(key) }));
  const data = [
    ...groups.map((group) => ({ group: group.title, items: itemsOf((key) => folderOf(key) === group.key) })),
    ...itemsOf((key) => !groups.some((group) => folderOf(key) === group.key)),
    ...kept,
  ].filter((each) => !("items" in each) || each.items.length > 0);
  return (
    <MultiSelect
      label={label}
      placeholder={picked.length === 0 ? placeholder : undefined}
      required={required}
      searchable
      autoFocus={autoFocus}
      disabled={disabled || catalogs.isPending}
      data={data}
      value={[...picked]}
      onChange={(keys) => { onPicked(keys, keys.flatMap((key) => entryAt.get(key) ?? [])); }}
      nothingFoundMessage={tCommon("states.noMatch")}
      renderOption={({ option }) => {
        const entry = entryAt.get(option.value);
        return (
          <Stack gap={0} {...(wholeOf(entries, option.value) === undefined ? {} : { ps: "lg" })}>
            <Text size="sm">{entry?.title ?? option.label}</Text>
            {entry !== undefined && <Text size="xs" c="dimmed" lineClamp={2} dir="auto">{aboutOf(entry)}</Text>}
          </Stack>
        );
      }}
    />
  );
};
