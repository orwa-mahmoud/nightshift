import { type Catalog, type CatalogSource, CATALOG_SOURCES } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Chip, Group, Switch } from "@mantine/core";
import { ActiveFilters } from "@shared/table/ActiveFilters";
import { FilterPopover, SearchField, ShapeTools, SortMenu } from "@shared/table/TableTools";
import { InPageBar } from "@shared/ui/PageActions";
import { useFormat } from "@shared/format";
import { activeWhen, type ListFilters } from "@shared/table/active-filters";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { EVERY_ENTRY, holdsHidden, type TreeFilter } from "./tree";
import type { Sort } from "./CatalogTree";

/** The sources the filter offers, in the order it lists them; a folder a project's rules add shows as its own badge, not here. */
const FILTER_SOURCES = [CATALOG_SOURCES.shipped, CATALOG_SOURCES.team, CATALOG_SOURCES.person] as const;

/** The filter's sources that some entry of `catalogs` comes from. */
const sourcesIn = (catalogs: readonly Catalog[]): CatalogSource[] => {
  const held = new Set(catalogs.flatMap((catalog) => catalog.entries.map((entry) => entry.source)));
  return FILTER_SOURCES.filter((source) => held.has(source));
};

interface Props {
  readonly catalogs: readonly Catalog[];
  /** The catalogs the page lists entries of now: the one picked, or every one while words are searched. */
  readonly listed: readonly Catalog[];
  readonly filter: TreeFilter;
  readonly onFilter: (filter: TreeFilter) => void;
  /** The orders the catalog on screen can be shown in, and the one it is in. */
  readonly sorts: readonly Sort[];
  readonly sort: Sort;
  readonly onSort: (sort: Sort) => void;
}

/** What the filter leaves out now. Hidden entries stay out until a person asks for them, which counts only where there are some. */
const useActiveCatalogFilters = ({ listed, filter, onFilter }: Pick<Props, "listed" | "filter" | "onFilter">): ListFilters => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const format = useFormat();
  const active = [
    ...activeWhen(filter.sources.length > 0, () => ({ id: "sources", name: t("filter.source"), value: format.names(filter.sources.map((source) => t(`sources.${source}`))), remove: () => { onFilter({ ...filter, sources: [] }); } })),
    ...activeWhen(!filter.showHidden && listed.some(holdsHidden), () => ({ id: "hidden", name: t("filter.hiddenEntries"), value: t("filter.leftOut"), remove: () => { onFilter({ ...filter, showHidden: true }); } })),
  ];
  return { active, clear: active.length === 0 ? undefined : () => { onFilter(EVERY_ENTRY); } };
};

/** The page's tools: the order, the filter by source and by what is hidden, and the search over every catalog. */
export const CatalogTools = ({ catalogs, listed, filter, onFilter, sorts, sort, onSort }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const present = useMemo(() => sourcesIn(catalogs), [catalogs]);
  const filters = useActiveCatalogFilters({ listed, filter, onFilter });
  return (
    <>
      <InPageBar slot="tools">
        <ShapeTools>
          <SortMenu options={sorts.map((value) => ({ value, label: t(`sort.${value}`) }))} value={sort} onChange={(value) => { onSort(sorts.find((each) => each === value) ?? "name"); }} />
          <FilterPopover filters={filters}>
            {/* A source is offered only when the catalogs hold entries from it, and only when there is a choice. */}
            {present.length > 1 && (
              <Chip.Group multiple value={[...filter.sources]} onChange={(values) => { onFilter({ ...filter, sources: FILTER_SOURCES.filter((source) => values.includes(source)) }); }}>
                <Group gap={6} aria-label={t("filter.sources")} role="group">
                  {present.map((source) => (
                    <Chip key={source} value={source} size="sm" variant="outline">
                      {t(`sources.${source}`)}
                    </Chip>
                  ))}
                </Group>
              </Chip.Group>
            )}
            <Switch size="sm" label={t("filter.hidden")} checked={filter.showHidden} onChange={(event) => { onFilter({ ...filter, showHidden: event.currentTarget.checked }); }} />
          </FilterPopover>
        </ShapeTools>
      </InPageBar>
      <InPageBar slot="search">
        <SearchField label={t("search.everywhere")} value={filter.text} onChange={(text) => { onFilter({ ...filter, text }); }} />
      </InPageBar>
      <ActiveFilters filters={filters} />
    </>
  );
};
