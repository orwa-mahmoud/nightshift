import type { AgentSession } from "@adapttable/ai";
import { tableAgent } from "@adapttable/ai-react";
import { loadLabels } from "@adapttable/i18n";
import { type ColumnInput, DataTable, PaginationFooter, type TableLabels } from "@adapttable/mantine";
import { filters, type TableLink, usePagination, useTableLink, useViews, views } from "@adapttable/react/features";
import { IconLayoutGrid, IconTable } from "@tabler/icons-react";
import classes from "./catalog-table.module.css";
import { ViewSwitch } from "../ui/ViewSwitch";
import { InPageBar } from "../ui/PageActions";
import { FilterTool, SearchTool, ShapeTools, SortTool } from "./TableTools";
import { ActiveFilters } from "./ActiveFilters";
import type { ListFilters } from "./active-filters";
import { OpenableCard } from "./CardTitle";
import { useColumnFilters } from "./column-filters";
import { type PageOrder, useOrderedAddress, useTableAddress } from "./use-table-address";
import type { ActionKind } from "@contracts/catalog";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { Group, Paper, Stack, useDirection } from "@mantine/core";
import { type ReactNode, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { reportError } from "../api/report-error";
import { useCatalog } from "../catalog/context";

const KINDS: Readonly<Record<string, ActionKind>> = {
  read: ACTION_KINDS.read,
  view: ACTION_KINDS.navigate,
  write: ACTION_KINDS.write,
  destructive: ACTION_KINDS.destructive,
};

/** The catalog key of one table's capability: `table.<table id>.<capability>`. */
export const tableActionKey = (tableId: string, capability: string): string => `table.${tableId}.${capability}`;

let callCounter = 0;

/**
 * Registers a live table's own capabilities (filter, sort, group, page, read) in the app's catalog
 * while the table is on screen. The table checks each call's arguments itself.
 */
const useTableInCatalog = (tableId: string, session: AgentSession | null): void => {
  const catalog = useCatalog();
  useEffect(() => {
    if (session === null) return undefined;
    const removers = session.catalog().map((entry) => {
      const guide = session.describe(entry.key);
      return catalog.register({
        descriptor: {
          key: tableActionKey(tableId, entry.key),
          kind: KINDS[entry.kind ?? "read"] ?? ACTION_KINDS.read,
          description: `${entry.summary} (on the ${tableId} table)`,
          arguments: NO_ARGUMENTS,
          jsonSchema: guide.input,
        },
        run: async (args) => {
          callCounter += 1;
          const result = await session.execute(entry.key, args, session.manifest().viewRevision, `${tableId}-${entry.key}-${String(Date.now())}-${String(callCounter)}`);
          if (!result.ok) throw new Error(result.error?.message ?? `the ${tableId} table refused ${entry.key}`);
          return result.result;
        },
      });
    });
    return () => {
      for (const remove of removers) remove();
    };
  }, [catalog, session, tableId]);
};

/** AdaptTable's own words in the active language; English while they load, or when it has none. */
const useTableLabels = (language: string): TableLabels | undefined => {
  const [labels, setLabels] = useState<TableLabels | undefined>(undefined);
  useEffect(() => {
    let current = true;
    loadLabels(language).then(
      (loaded) => {
        if (current) setLabels(loaded);
      },
      (error: unknown) => { reportError(error, `table-labels:${language}`); },
    );
    return () => {
      current = false;
    };
  }, [language]);
  return labels;
};

/** The built-in layouts, the app's cards first. */
const CARDS = "cards";
const TABLE = "table";
/** Orders layouts with the app's cards first, the rest as the table lists them. */
const cardsFirst = (left: { readonly key: string }, right: { readonly key: string }): number => Number(right.key === CARDS) - Number(left.key === CARDS);

/** The table root the app's styles hang from; a class the stylesheet lacks is left out rather than set empty. */
const TABLE_CLASSES = Object.fromEntries(Object.entries({ root: classes.root }).filter((entry): entry is [string, string] => entry[1] !== undefined));

const LAYOUT_ICONS: Readonly<Record<string, ReactNode>> = {
  [CARDS]: <IconLayoutGrid size={16} />,
  [TABLE]: <IconTable size={16} />,
};

/** The keys of every column, nested ones too, that declares a filter. */
const filterKeysOf = <TRow,>(columns: readonly ColumnInput<TRow>[]): string[] =>
  columns.flatMap((column) => {
    if ("children" in column) return filterKeysOf(column.children);
    return column.filter === undefined ? [] : [column.key];
  });

/** A list's sort, filter and layout tools; a page that chooses the layout itself has no switch for it. */
const ListTools = <TRow,>({ link, keys, filters, highestFirst, layouts, chosen }: Readonly<{ link: TableLink<TRow>; keys: readonly string[]; filters: ListFilters; highestFirst: readonly string[]; layouts: ReturnType<typeof useViews<TRow>>; chosen: boolean }>) => {
  const { t } = useTranslation();
  return (
    <Group gap="xs" wrap="nowrap">
      <ShapeTools>
        <SortTool link={link} highestFirst={highestFirst} />
        <FilterTool link={link} keys={keys} filters={filters} />
      </ShapeTools>
      {!chosen && layouts.ready && (
        <ViewSwitch
          inBar
          iconsOnly
          label={t("tableTools.layout")}
          value={layouts.mode}
          onChange={layouts.setMode}
          options={[...layouts.modes].sort(cardsFirst).map((mode) => ({ value: mode.key, label: mode.label, icon: LAYOUT_ICONS[mode.key] }))}
        />
      )}
    </Group>
  );
};

interface Props<TRow> {
  /** Names the table in the catalog: its actions are `table.<tableId>.<capability>`. */
  readonly tableId: string;
  readonly rows: readonly TRow[];
  readonly columns: ColumnInput<TRow>[];
  readonly rowKey: (row: TRow) => string;
  readonly onRowClick?: (row: TRow) => void;
  readonly label: string;
  /** The row as the app's own card. With one, the list opens as cards drawn this way, and the table, which shows and does the same, is a switch away. */
  readonly card?: (row: TRow) => ReactNode;
  /**
   * Where the list's search, sort, filter and layout tools sit: in the page bar when the list is the
   * page, or in a row above the list when it is one part of a dialog or panel. With `none` the page
   * brings its own, and the list shows only its rows.
   */
  readonly toolsIn?: "bar" | "list" | "none";
  /**
   * The layout to show, `cards` or `table`, when the page chooses it itself (and keeps it, say in
   * its address); the list's own layout switch is then left out.
   */
  readonly layout?: string;
  /** The order the page keeps itself, for a list whose page brings its own tools: the heads show it and set it. */
  readonly order?: PageOrder;
  /** The list is long and looked through by name: it opens as the table and its rows come in pages. */
  readonly paged?: boolean;
  /** The columns the sort menu starts with the highest of, such as how much a shift used. */
  readonly highestFirst?: readonly string[];
}

const NO_COLUMNS: readonly string[] = [];

/** The ways through a list whose rows come in pages. */
const Pager = ({ pages: { defaultLimit, total, ...pages }, labels }: Readonly<{ pages: ReturnType<typeof usePagination>; labels: TableLabels | undefined }>) => (
  <Paper className={classes.pager} px="md" py="xs" data-testid="list-pager">
    <PaginationFooter {...pages} {...(defaultLimit === undefined ? {} : { defaultLimit })} {...(total === undefined ? {} : { total })} {...(labels === undefined ? {} : { labels })} />
  </Paper>
);

/**
 * Every list in the app: an AdaptTable table whose filters, sorting and views agents can drive too, loading more rows as it scrolls or, when asked, a page at a time.
 * Given a card, it opens in AdaptTable's cards layout with each card drawn the app's way, and the table is the other layout.
 * The table's own toolbar stays off: the app's tools drive the same table state through its link. A column whose
 * filter is marked `external` gets a place in the filter menu. The page's own list keeps its sorting and filters in
 * the address as they are; a list that is one part of the page keeps them under its own name, apart from the page's.
 */
export const CatalogTable = <TRow,>({ tableId, rows, columns, rowKey, onRowClick, label, card, toolsIn = "bar", layout, order, paged = false, highestFirst = NO_COLUMNS }: Readonly<Props<TRow>>) => {
  const { i18n } = useTranslation();
  const { dir } = useDirection();
  const [session, setSession] = useState<AgentSession | null>(null);
  const labels = useTableLabels(i18n.language);
  const link = useTableLink<TRow>();
  const layouts = useViews(link);
  const pages = usePagination(link);
  const filterKeys = useMemo(() => filterKeysOf(columns), [columns]);
  const narrowed = useColumnFilters(link, filterKeys);
  const address = useTableAddress();
  // A page that brings its own tools keeps their choices in its address itself, the order among them.
  const apart = useOrderedAddress(order);
  const features = useMemo(
    () => [
      tableAgent({ tableId, writePolicy: "deny", bridge: { attach: setSession } }),
      link.feature,
      // The filter engine reads each column's own filter; the list declares none beyond them.
      ...(filterKeys.length === 0 ? [] : [filters<TRow>([])]),
      ...(card === undefined ? [] : [views<TRow>({ defaultMode: layout ?? (paged ? TABLE : CARDS) })]),
    ],
    [tableId, card, link.feature, filterKeys.length, paged, layout],
  );
  const { ready: layoutsReady, mode: layoutMode, setMode: setLayoutMode } = layouts;
  useEffect(() => {
    if (layout !== undefined && layoutsReady && layoutMode !== layout) setLayoutMode(layout);
  }, [layout, layoutsReady, layoutMode, setLayoutMode]);
  useTableInCatalog(tableId, session);
  // A card opens through its own title button, so every card is a Tab stop; the table's rows keep its row press.
  const cardsShown = card !== undefined && layouts.mode === CARDS;
  const rowPress = onRowClick === undefined || cardsShown ? {} : { onRowClick };
  const renderCard = card === undefined ? undefined : (row: TRow) => <OpenableCard onOpen={onRowClick === undefined ? undefined : () => { onRowClick(row); }}>{card(row)}</OpenableCard>;
  return (
    <Stack gap="sm">
      {narrowed.readers}
      {toolsIn === "bar" && (
        <>
          <InPageBar slot="tools"><ListTools link={link} keys={filterKeys} filters={narrowed.filters} highestFirst={highestFirst} layouts={layouts} chosen={layout !== undefined} /></InPageBar>
          <InPageBar slot="search">
            <SearchTool link={link} />
          </InPageBar>
        </>
      )}
      {toolsIn === "list" && (
        <Group justify="flex-end" gap="xs">
          <ListTools link={link} keys={filterKeys} filters={narrowed.filters} highestFirst={highestFirst} layouts={layouts} chosen={layout !== undefined} />
          <SearchTool link={link} />
        </Group>
      )}
      {toolsIn !== "none" && <ActiveFilters filters={narrowed.filters} />}
      <DataTable<TRow>
      data={rows}
      columns={columns}
      rowKey={rowKey}
      features={features}
      urlAdapter={toolsIn === "none" ? apart : address}
      tableLabel={label}
      locale={i18n.language}
      dir={dir}
      density="compact"
      paginationMode={paged ? "paged" : "infinite"}
      pager={false}
      searchable={false}
      sortByOptions={[]}
      classNames={TABLE_CLASSES}
      {...(renderCard === undefined ? {} : { renderCard })}
      {...(labels === undefined ? {} : { labels })}
      {...(toolsIn === "list" ? { urlKey: tableId } : {})}
      {...rowPress}
      />
      {paged && pages.ready && <Pager pages={pages} labels={labels} />}
    </Stack>
  );
};
