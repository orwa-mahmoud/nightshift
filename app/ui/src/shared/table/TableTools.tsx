import { type SortDirection, type TableLink, useFilter, useSearch, useSort } from "@adapttable/react/features";
import { ActionIcon, Button, CloseButton, Indicator, Menu, Popover, Stack, TextInput, Tooltip } from "@mantine/core";
import { IconArrowsSort, IconCheck, IconFilter, IconSearch, IconSortAscending, IconSortDescending, IconX } from "@tabler/icons-react";
import { type ReactNode, useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { isComposing } from "@shared/hooks/composing";
import bar from "../ui/page-bar.module.css";
import { RELEASES_FOCUS } from "@shared/ui/releases-focus";

const ICON = 18;
const SEARCH_WIDTH = 220;
const SORT_ASCENDING: SortDirection = "asc";
const SORT_DESCENDING: SortDirection = "desc";

/** A tool's look: quiet while it changes nothing, lit in the primary colour while it shapes the list. */
const toolLook = (on: boolean) => (on ? { variant: "light" as const } : { variant: "subtle" as const, color: "gray" });

/** The mark beside a menu choice: a tick on the chosen one, the same room on the rest. The choice itself says which is current, for a reader who sees no tick. */
const Tick = ({ on }: Readonly<{ on: boolean }>) => (on ? <IconCheck size={16} /> : <span style={{ display: "inline-block", width: 16 }} />);

/** A search in the page's bar: an icon that opens into a field, and stays open while it holds a term. */
export const SearchField = ({ label, value, onChange }: Readonly<{ label: string; value: string; onChange: (value: string) => void }>) => {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  if (!open && value === "") {
    return (
      <Tooltip label={label}>
        <ActionIcon className={bar.round} variant="default" size={36} radius="xl" aria-label={label} onClick={() => { setOpen(true); }}>
          <IconSearch size={ICON} />
        </ActionIcon>
      </Tooltip>
    );
  }
  return (
    <TextInput
      autoFocus={open}
      size="sm"
      radius="xl"
      w={SEARCH_WIDTH}
      maw="100%"
      aria-label={label}
      placeholder={label}
      leftSection={<IconSearch size={16} />}
      rightSection={<CloseButton size="sm" aria-label={t("actions.close")} onClick={() => { onChange(""); setOpen(false); }} />}
      value={value}
      onChange={(event) => { onChange(event.currentTarget.value); }}
      onBlur={() => { if (value === "") setOpen(false); }}
      onKeyDown={(event) => {
        if (event.key !== "Escape" || isComposing(event.nativeEvent)) return;
        onChange("");
        setOpen(false);
      }}
    />
  );
};

/** The search of a table, over its own rows. */
export const SearchTool = <TRow,>({ link }: Readonly<{ link: TableLink<TRow> }>) => {
  const { t } = useTranslation();
  const search = useSearch(link);
  if (!search.ready) return null;
  return <SearchField label={t("tableTools.search")} value={search.value} onChange={(value) => { if (value === "") search.clear(); else search.set(value); }} />;
};

/** Sort and filter side by side in one pill, as tools that both shape the list. */
export const ShapeTools = ({ children }: Readonly<{ children: ReactNode }>) => <span className={bar.pill}>{children}</span>;

interface Choice {
  readonly value: string;
  readonly label: string;
}

/** A list's sort: one menu with what to sort by, then which way, then how to group where a list can be. */
export const SortMenu = ({ options, value, direction, onChange, group }: Readonly<{
  options: readonly Choice[];
  /** What the list is sorted by; undefined while it keeps its own order. */
  value: string | undefined;
  /** Left out by a list that sorts one way only. */
  direction?: SortDirection;
  onChange: (value: string, direction: SortDirection) => void;
  group?: { readonly options: readonly Choice[]; readonly value: string; readonly onChange: (value: string) => void };
}>) => {
  const { t } = useTranslation();
  return (
    <Menu position="bottom-end" width={220} shadow="md" radius="md">
      <Tooltip label={t("tableTools.sort")}>
        <Menu.Target>
          <ActionIcon {...toolLook(value !== undefined)} size={32} radius="xl" aria-label={t("tableTools.sort")}>
            <IconArrowsSort size={ICON} />
          </ActionIcon>
        </Menu.Target>
      </Tooltip>
      <Menu.Dropdown>
        <Menu.Label>{t("tableTools.sortBy")}</Menu.Label>
        {options.map((option) => (
          <Menu.Item key={option.value} aria-current={option.value === value} leftSection={<Tick on={option.value === value} />} onClick={() => { onChange(option.value, direction ?? SORT_ASCENDING); }}>
            {option.label}
          </Menu.Item>
        ))}
        {direction !== undefined && (
          <>
            <Menu.Divider />
            <Menu.Label>{t("tableTools.order")}</Menu.Label>
            {[
              { key: SORT_ASCENDING, label: t("tableTools.ascending"), icon: <IconSortAscending size={16} /> },
              { key: SORT_DESCENDING, label: t("tableTools.descending"), icon: <IconSortDescending size={16} /> },
            ].map((order) => (
              <Menu.Item key={order.key} disabled={value === undefined} aria-current={value !== undefined && direction === order.key} leftSection={<Tick on={value !== undefined && direction === order.key} />} rightSection={order.icon} onClick={() => { if (value !== undefined) onChange(value, order.key); }}>
                {order.label}
              </Menu.Item>
            ))}
          </>
        )}
        {group !== undefined && (
          <>
            <Menu.Divider />
            <Menu.Label>{t("tableTools.group")}</Menu.Label>
            {group.options.map((option) => (
              <Menu.Item key={option.value} aria-current={option.value === group.value} leftSection={<Tick on={option.value === group.value} />} onClick={() => { group.onChange(option.value); }}>
                {option.label}
              </Menu.Item>
            ))}
          </>
        )}
      </Menu.Dropdown>
    </Menu>
  );
};

/** The sort of a table, over its own columns. One of `highestFirst` starts with its highest on top; any other takes the order the list is in. */
export const SortTool = <TRow,>({ link, highestFirst }: Readonly<{ link: TableLink<TRow>; highestFirst: readonly string[] }>) => {
  const sort = useSort(link);
  if (!sort.ready || sort.options.length === 0) return null;
  // The column already chosen comes with the order the person picked for it.
  const choose = (value: string, direction: SortDirection) => { sort.set(value, value !== sort.value && highestFirst.includes(value) ? SORT_DESCENDING : direction); };
  return <SortMenu options={sort.options} value={sort.value} direction={sort.direction ?? SORT_ASCENDING} onChange={choose} />;
};

/** The room a window of filters leaves to the edge of the page. */
const FILTERS_EDGE_PX = 5;

/** A window of filters taller than its room, such as on a phone, scrolls. Any other does not, so a list opened in it may reach past its edge. */
const FILTERS_FIT = {
  size: {
    padding: FILTERS_EDGE_PX,
    apply: ({ availableHeight, elements: { floating } }: Readonly<{ availableHeight: number; elements: { readonly floating: HTMLElement } }>) => {
      const isTaller = floating.scrollHeight > availableHeight;
      Object.assign(floating.style, { maxHeight: isTaller ? `${String(availableHeight)}px` : "", overflowY: isTaller ? "auto" : "" });
    },
  },
};

/** A list's filters that need more than a choice, such as dates, behind the same funnel as a table's own. */
export const FilterPopover = ({ active, children }: Readonly<{ active: boolean; children: ReactNode }>) => {
  const { t } = useTranslation();
  return (
    <Indicator disabled={!active} size={8} offset={6}>
      <Popover position="bottom-end" shadow="md" radius="md" trapFocus middlewares={FILTERS_FIT} {...RELEASES_FOCUS}>
        <Tooltip label={t("tableTools.filter")}>
          <Popover.Target>
            <ActionIcon {...toolLook(active)} size={32} radius="xl" aria-label={t("tableTools.filter")}>
              <IconFilter size={ICON} />
            </ActionIcon>
          </Popover.Target>
        </Tooltip>
        <Popover.Dropdown>
          <Stack gap="sm">{children}</Stack>
        </Popover.Dropdown>
      </Popover>
    </Indicator>
  );
};

/** Clears a window of filters. With nothing to clear it stays and does nothing, so pressing it never drops the focus out of the window. */
export const ClearFilters = ({ label, active, onClear }: Readonly<{ label: string; active: boolean; onClear: () => void }>) => (
  <Button size="compact-sm" variant="subtle" leftSection={<IconX size={14} />} aria-disabled={!active} {...(active ? {} : { "data-disabled": true })} onClick={() => { if (active) onClear(); }}>
    {label}
  </Button>
);

const isChosen = (current: unknown, option: string): boolean => (Array.isArray(current) ? current.includes(option) : current === option);

/** One filter of the list, as a group of choices in the filter menu; it reports whether it narrows the list. */
const FilterGroup = <TRow,>({ link, filterKey, onActive }: Readonly<{ link: TableLink<TRow>; filterKey: string; onActive: (key: string, active: boolean) => void }>) => {
  const { t } = useTranslation();
  const filter = useFilter(link, filterKey);
  const { active, ready } = filter;
  useEffect(() => { onActive(filterKey, ready && active); }, [onActive, filterKey, ready, active]);
  if (!ready) return null;
  return (
    <>
      <Menu.Label>{filter.label}</Menu.Label>
      <Menu.Item aria-current={!active} leftSection={<Tick on={!active} />} onClick={() => { filter.clear(); }}>
        {t("tableTools.all")}
      </Menu.Item>
      {filter.options.map((option) => (
        <Menu.Item key={option.value} aria-current={isChosen(filter.value, option.value)} leftSection={<Tick on={isChosen(filter.value, option.value)} />} onClick={() => { filter.set(option.value); }}>
          {option.label}
        </Menu.Item>
      ))}
    </>
  );
};

/** The list's filters in one menu, the icon marked while any of them narrows the list. */
export const FilterTool = <TRow,>({ link, keys }: Readonly<{ link: TableLink<TRow>; keys: readonly string[] }>) => {
  const { t } = useTranslation();
  const [active, setActive] = useState<ReadonlySet<string>>(new Set());
  const onActive = useCallback((key: string, on: boolean) => {
    setActive((current) => {
      if (current.has(key) === on) return current;
      const next = new Set(current);
      if (on) next.add(key);
      else next.delete(key);
      return next;
    });
  }, []);
  if (keys.length === 0) return null;
  return (
    <Indicator disabled={active.size === 0} size={8} offset={6}>
      <Menu position="bottom-end" width={240} shadow="md" radius="md" keepMounted>
        <Tooltip label={t("tableTools.filter")}>
          <Menu.Target>
            <ActionIcon {...toolLook(active.size > 0)} size={32} radius="xl" aria-label={t("tableTools.filter")}>
              <IconFilter size={ICON} />
            </ActionIcon>
          </Menu.Target>
        </Tooltip>
        <Menu.Dropdown>
          {keys.map((key, index) => (
            <div key={key}>
              {index > 0 && <Menu.Divider />}
              <FilterGroup link={link} filterKey={key} onActive={onActive} />
            </div>
          ))}
        </Menu.Dropdown>
      </Menu>
    </Indicator>
  );
};
