import type { AgentSession } from "@adapttable/ai";
import { tableAgent } from "@adapttable/ai-react";
import { loadLabels } from "@adapttable/i18n";
import { type ColumnInput, DataTable, PaginationFooter, type TableLabels } from "@adapttable/mantine";
import { filters, type TableLink, usePagination, useSort, useTableLink, useViews, views } from "@adapttable/react/features";
import { IconChartBar, IconLayoutGrid, IconTable } from "@tabler/icons-react";
import classes from "./catalog-table.module.css";
import { isCopying } from "./row-press";
import page from "../ui/page.module.css";
import surfaces from "../ui/surfaces.module.css";
import { ChooseAll } from "../ui/ChooseAll";
import { ViewSwitch } from "../ui/ViewSwitch";
import { InPageBar } from "../ui/PageActions";
import { InSectionBar } from "../ui/SectionBar";
import { FilterTool, SearchTool, ShapeTools, SortTool } from "./TableTools";
import { ActiveFilters } from "./ActiveFilters";
import type { ListFilters } from "./active-filters";
import { OpenableCard } from "./CardTitle";
import { useColumnFilters } from "./column-filters";
import { useTableRoom } from "./use-table-room";
import { type PageOrder, type StartOrder, useOrderedAddress, useTableAddress } from "./use-table-address";
import type { ActionKind } from "@contracts/catalog";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { Box, Group, Paper, Stack, Text, useDirection } from "@mantine/core";
import { type ReactNode, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { reportError } from "../api/report-error";
import { useLocalStorage, useMediaQuery } from "@mantine/hooks";
import { classNames } from "@core/class-names";
import { LAYOUT } from "@core/constants";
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

/** Where this browser keeps how one list was last shown, by the list's id. */
const KEPT = "nightshift.list.";

/** The layout the person picked for the list `tableId` in this browser; undefined until they pick one. */
const useKeptLayout = (tableId: string): readonly [string | undefined, (mode: string) => void] => {
  const [kept, keep] = useLocalStorage({ key: `${KEPT}${tableId}`, defaultValue: "", getInitialValueInEffect: false });
  return [kept === CARDS || kept === TABLE ? kept : undefined, keep];
};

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

/** How a list is laid out, and what changes it; a page that brings its own switch leaves the change out. */
interface LayoutChoice {
  readonly mode: string;
  readonly onChange: ((mode: string) => void) | undefined;
}

/** A list's sort, filter and layout tools. */
const ListTools = <TRow,>({ link, keys, filters, highestFirst, layouts, choice }: Readonly<{ link: TableLink<TRow>; keys: readonly string[]; filters: ListFilters; highestFirst: readonly string[]; layouts: ReturnType<typeof useViews<TRow>>; choice: LayoutChoice }>) => {
  const { t } = useTranslation();
  return (
    <Group gap="xs" wrap="nowrap">
      <ShapeTools>
        <SortTool link={link} highestFirst={highestFirst} />
        <FilterTool link={link} keys={keys} filters={filters} />
      </ShapeTools>
      {choice.onChange !== undefined && layouts.ready && (
        <ViewSwitch
          inBar
          iconsOnly
          label={t("tableTools.layout")}
          value={choice.mode}
          onChange={choice.onChange}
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
   * page, or with the list when it is one part of a page, dialog or panel: in the bar of the sections it is in, or in a row above it. With `none` the page
   * brings its own, and the list shows only its rows.
   */
  readonly toolsIn?: "bar" | "list" | "none";
  /**
   * The layout to show, `cards` or `table`, when the page chooses it itself (and keeps it, say in
   * its address); the list's own layout switch is then left out, unless `onLayout` takes its choice.
   */
  readonly layout?: string;
  /** Keeps the layout the person picks in the list's own switch, for a page that chooses `layout` itself. */
  readonly onLayout?: (layout: string) => void;
  /** The order the page keeps itself, for a list whose page brings its own tools: the heads show it and set it. */
  readonly order?: PageOrder;
  /** The list is long and looked through by name: it opens as the table and its rows come in pages. */
  readonly paged?: boolean;
  /** The list compares figures, so it opens as the table where that fits. */
  readonly opensAsTable?: boolean;
  /** The list's title, on the panel its table stands on. */
  readonly title?: string;
  /** The order the list opens in, for a list whose tools sit in the page bar. */
  readonly startOrder?: StartOrder;
  /** Choosing every row at once, for a list whose rows are chosen for one action. It is offered only while no search or filter hides a row, so nothing out of sight is chosen. */
  readonly choosing?: { readonly all: readonly string[]; readonly chosen: readonly string[]; readonly onChange: (chosen: readonly string[]) => void };
  /** The button that adds to the list, after its search, for a list whose tools sit with it. */
  readonly adds?: ReactNode;
  /** The columns the sort menu starts with the highest of, such as how much a shift used. */
  readonly highestFirst?: readonly string[];
}

const NO_COLUMNS: readonly string[] = [];

/** The keys a list gives the column that names its rows. */
const NAME_COLUMNS: ReadonlySet<string> = new Set(["title", "name"]);

/** Where the column that names a row stands, counted from one: the first, where no column says it is the name. */
const nameAt = <TRow,>(columns: readonly ColumnInput<TRow>[]): number => Math.max(0, columns.findIndex((column) => "key" in column && NAME_COLUMNS.has(column.key))) + 1;

/** A list's title, with the order it opens in said beside it while that holds. */
const ListTitle = <TRow,>({ link, title, start }: Readonly<{ link: TableLink<TRow>; title: string; start: StartOrder | undefined }>) => {
  const sort = useSort(link);
  return (
    <Group gap="xs" mb="md">
      <IconChartBar size={18} color="var(--mantine-primary-color-filled)" />
      <Text fw={600}>{title}</Text>
      {start !== undefined && sort.value === start.column && sort.direction === start.direction && <Text size="sm" c="dimmed">{start.note}</Text>}
    </Group>
  );
};

/** A list's tools and its search, in the page's bar or in the head of its own section. */
const PlacedTools = <TRow,>({ link, place, adds, children }: Readonly<{ link: TableLink<TRow>; place: NonNullable<Props<TRow>["toolsIn"]>; adds: ReactNode; children: ReactNode }>) => {
  if (place === "none") return null;
  const search = <SearchTool link={link} />;
  if (place === "bar") {
    return (
      <>
        <InPageBar slot="tools">{children}</InPageBar>
        <InPageBar slot="search">{search}</InPageBar>
      </>
    );
  }
  const own = (
    <Group gap="xs" wrap="nowrap">
      {children}
      {search}
      {adds}
    </Group>
  );
  return (
    <InSectionBar
      alone={
        <Group justify="flex-end" gap="xs">
          {own}
        </Group>
      }
    >
      {own}
    </InSectionBar>
  );
};

/** Draws a row as its card, which opens the row where the list opens its rows. */
const openableCard = <TRow,>(card: (row: TRow) => ReactNode, onRowClick: Props<TRow>["onRowClick"]) => (row: TRow): ReactNode => (
  <OpenableCard onOpen={onRowClick === undefined ? undefined : () => { onRowClick(row); }}>{card(row)}</OpenableCard>
);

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
export const CatalogTable = <TRow,>({ tableId, rows, columns, rowKey, onRowClick, label, card, toolsIn = "bar", layout, onLayout, order, paged = false, highestFirst = NO_COLUMNS, title, startOrder, choosing, adds, opensAsTable = paged }: Readonly<Props<TRow>>) => {
  const { i18n } = useTranslation();
  const { dir } = useDirection();
  const { watch, tooNarrow } = useTableRoom();
  const narrow = useMediaQuery(`(max-width: ${String(LAYOUT.cardsMaxWidth)}px)`) || tooNarrow;
  const [kept, keep] = useKeptLayout(tableId);
  // A table that may not fit opens as cards. One the person asked for stays, and scrolls sideways.
  const shownAs = layout ?? kept ?? (opensAsTable && !narrow ? TABLE : CARDS);
  const [session, setSession] = useState<AgentSession | null>(null);
  const labels = useTableLabels(i18n.language);
  const link = useTableLink<TRow>();
  const layouts = useViews(link);
  const pages = usePagination(link);
  const filterKeys = useMemo(() => filterKeysOf(columns), [columns]);
  const narrowed = useColumnFilters(link, filterKeys);
  const address = useTableAddress(startOrder);
  // A page that brings its own tools keeps their choices in its address itself, the order among them.
  const apart = useOrderedAddress(order);
  const features = useMemo(
    () => [
      tableAgent({ tableId, writePolicy: "deny", bridge: { attach: setSession } }),
      link.feature,
      // The filter engine reads each column's own filter; the list declares none beyond them.
      ...(filterKeys.length === 0 ? [] : [filters<TRow>([])]),
      ...(card === undefined ? [] : [views<TRow>({ defaultMode: shownAs })]),
    ],
    [tableId, card, link.feature, filterKeys.length, shownAs],
  );
  const { ready: layoutsReady, mode: layoutMode, setMode: setLayoutMode } = layouts;
  useEffect(() => {
    if (layoutsReady && layoutMode !== shownAs) setLayoutMode(shownAs);
  }, [shownAs, layoutsReady, layoutMode, setLayoutMode]);
  useTableInCatalog(tableId, session);
  const choice: LayoutChoice = { mode: shownAs, onChange: layout === undefined ? keep : onLayout };
  // A card opens through its own title button, so every card is a Tab stop; the table's rows keep its row press.
  const cardsShown = card !== undefined && layouts.mode === CARDS;
  const rowPress = onRowClick === undefined || cardsShown ? {} : { onRowClick: (row: TRow) => { if (!isCopying()) onRowClick(row); } };
  const renderCard = card === undefined ? undefined : openableCard(card, onRowClick);
  const listTools = <ListTools link={link} keys={filterKeys} filters={narrowed.filters} highestFirst={highestFirst} layouts={layouts} choice={choice} />;
  return (
    <Stack gap="sm">
      {narrowed.readers}
      <PlacedTools link={link} place={toolsIn} adds={adds}>{listTools}</PlacedTools>
      {toolsIn !== "none" && <ActiveFilters filters={narrowed.filters} />}
      {choosing !== undefined && !narrowed.isNarrowed && <ChooseAll {...choosing} onPage />}
      <Box ref={watch} {...(cardsShown ? {} : { className: classNames(classes.panel, page.board, surfaces.solid), "data-name-at": nameAt(columns) })}>
      {title !== undefined && <ListTitle link={link} title={title} start={startOrder} />}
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
      // The app chooses between its cards and the table itself.
      forceMobile={false}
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
      </Box>
      {paged && pages.ready && <Pager pages={pages} labels={labels} />}
    </Stack>
  );
};
