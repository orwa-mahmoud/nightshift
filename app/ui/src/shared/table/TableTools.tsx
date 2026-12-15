import { type SortDirection, type TableLink, useFilter, useSearch, useSort } from "@adapttable/react/features";
import { ActionIcon, CloseButton, Indicator, Menu, TextInput, Tooltip } from "@mantine/core";
import { IconArrowsSort, IconCheck, IconFilter, IconSearch, IconSortAscending, IconSortDescending } from "@tabler/icons-react";
import { type ReactNode, useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import bar from "../ui/page-bar.module.css";

const ICON = 18;
const SEARCH_WIDTH = 220;
const SORT_ASCENDING: SortDirection = "asc";
const SORT_DESCENDING: SortDirection = "desc";

/** A tool's look: quiet while it changes nothing, lit in the primary colour while it shapes the list. */
const toolLook = (on: boolean) => (on ? { variant: "light" as const } : { variant: "subtle" as const, color: "gray" });

/** The mark beside a menu choice: a tick on the chosen one, the same room on the rest. */
const Tick = ({ on }: Readonly<{ on: boolean }>) => (on ? <IconCheck size={16} /> : <span style={{ display: "inline-block", width: 16 }} />);

/** The list's search: an icon that opens into a field, and stays open while it holds a term; a `standing` one is always the field. */
export const SearchTool = <TRow,>({ link, standing = false }: Readonly<{ link: TableLink<TRow>; standing?: boolean }>) => {
  const { t } = useTranslation();
  const search = useSearch(link);
  const [open, setOpen] = useState(false);
  if (!search.ready) return null;
  if (!standing && !open && search.value === "") {
    return (
      <Tooltip label={t("tableTools.search")}>
        <ActionIcon className={bar.round} variant="default" size={36} radius="xl" aria-label={t("tableTools.search")} onClick={() => { setOpen(true); }}>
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
      aria-label={t("tableTools.search")}
      placeholder={t("tableTools.search")}
      leftSection={<IconSearch size={16} />}
      rightSection={(!standing || search.value !== "") && <CloseButton size="sm" aria-label={t("actions.close")} onClick={() => { search.clear(); setOpen(false); }} />}
      value={search.value}
      onChange={(event) => { search.set(event.currentTarget.value); }}
      onBlur={() => { if (search.value === "") setOpen(false); }}
      onKeyDown={(event) => {
        if (event.key !== "Escape") return;
        search.clear();
        setOpen(false);
      }}
    />
  );
};

/** Sort and filter side by side in one pill, as tools that both shape the list. */
export const ShapeTools = ({ children }: Readonly<{ children: ReactNode }>) => <span className={bar.pill}>{children}</span>;

/** The list's sort: one menu with what to sort by, then which way. */
export const SortTool = <TRow,>({ link }: Readonly<{ link: TableLink<TRow> }>) => {
  const { t } = useTranslation();
  const sort = useSort(link);
  if (!sort.ready || sort.options.length === 0) return null;
  const { value } = sort;
  const direction = sort.direction ?? SORT_ASCENDING;
  return (
    <Menu position="bottom-end" width={220} shadow="md" radius="md">
      <Menu.Target>
        <Tooltip label={t("tableTools.sort")}>
          <ActionIcon {...toolLook(value !== undefined)} size={32} radius="xl" aria-label={t("tableTools.sort")}>
            <IconArrowsSort size={ICON} />
          </ActionIcon>
        </Tooltip>
      </Menu.Target>
      <Menu.Dropdown>
        <Menu.Label>{t("tableTools.sortBy")}</Menu.Label>
        {sort.options.map((option) => (
          <Menu.Item key={option.value} leftSection={<Tick on={option.value === value} />} onClick={() => { sort.set(option.value, direction); }}>
            {option.label}
          </Menu.Item>
        ))}
        <Menu.Divider />
        <Menu.Label>{t("tableTools.order")}</Menu.Label>
        {[
          { key: SORT_ASCENDING, label: t("tableTools.ascending"), icon: <IconSortAscending size={16} /> },
          { key: SORT_DESCENDING, label: t("tableTools.descending"), icon: <IconSortDescending size={16} /> },
        ].map((order) => (
          <Menu.Item
            key={order.key}
            disabled={value === undefined}
            leftSection={<Tick on={value !== undefined && direction === order.key} />}
            rightSection={order.icon}
            onClick={() => { if (value !== undefined) sort.set(value, order.key); }}
          >
            {order.label}
          </Menu.Item>
        ))}
      </Menu.Dropdown>
    </Menu>
  );
};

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
      <Menu.Item leftSection={<Tick on={!active} />} onClick={() => { filter.clear(); }}>
        {t("tableTools.all")}
      </Menu.Item>
      {filter.options.map((option) => (
        <Menu.Item key={option.value} leftSection={<Tick on={isChosen(filter.value, option.value)} />} onClick={() => { filter.set(option.value); }}>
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
        <Menu.Target>
          <Tooltip label={t("tableTools.filter")}>
            <ActionIcon {...toolLook(active.size > 0)} size={32} radius="xl" aria-label={t("tableTools.filter")}>
              <IconFilter size={ICON} />
            </ActionIcon>
          </Tooltip>
        </Menu.Target>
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
