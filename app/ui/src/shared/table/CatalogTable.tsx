import type { AgentSession } from "@adapttable/ai";
import { tableAgent } from "@adapttable/ai-react";
import { loadLabels } from "@adapttable/i18n";
import { type ColumnInput, DataTable, type TableLabels } from "@adapttable/mantine";
import { useTableLink, useViews, views } from "@adapttable/react/features";
import { IconCards, IconTable } from "@tabler/icons-react";
import classes from "./catalog-table.module.css";
import { ViewSwitch } from "../ui/ViewSwitch";
import type { ActionKind } from "@contracts/catalog";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { useDirection } from "@mantine/core";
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
export const useTableInCatalog = (tableId: string, session: AgentSession | null): void => {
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
/** The table root the app's styles hang from; a class the stylesheet lacks is left out rather than set empty. */
const TABLE_CLASSES = Object.fromEntries(Object.entries({ root: classes.root }).filter((entry): entry is [string, string] => entry[1] !== undefined));

const LAYOUT_ICONS: Readonly<Record<string, ReactNode>> = {
  [CARDS]: <IconCards size={16} />,
  table: <IconTable size={16} />,
};

interface Props<TRow> {
  /** Names the table in the catalog: its actions are `table.<tableId>.<capability>`. */
  readonly tableId: string;
  readonly rows: readonly TRow[];
  readonly columns: ColumnInput<TRow>[];
  readonly rowKey: (row: TRow) => string;
  readonly onRowClick?: (row: TRow) => void;
  readonly label: string;
  /** The row as the app's own card. With one, the list opens as cards drawn this way, and the table is a switch away. */
  readonly card?: (row: TRow) => ReactNode;
  /** The page's name, at the start of the table's toolbar, when the table is the page. */
  readonly title?: ReactNode;
}

/**
 * Every list in the app: an AdaptTable table whose filters, sorting and views agents can drive too, loading more rows as it scrolls.
 * Given a card, it opens in AdaptTable's cards layout with each card drawn the app's way, and the table is the other layout.
 */
export const CatalogTable = <TRow,>({ tableId, rows, columns, rowKey, onRowClick, label, card, title }: Readonly<Props<TRow>>) => {
  const { i18n } = useTranslation();
  const { dir } = useDirection();
  const [session, setSession] = useState<AgentSession | null>(null);
  const labels = useTableLabels(i18n.language);
  const link = useTableLink<TRow>();
  const layouts = useViews(link);
  const features = useMemo(
    () => [
      tableAgent({ tableId, writePolicy: "deny", bridge: { attach: setSession } }),
      ...(card === undefined
        ? []
        : [
            link.feature,
            views<TRow>({ defaultMode: CARDS }),
          ]),
    ],
    [tableId, card, link.feature],
  );
  const layoutSwitch = layouts.ready && (
    <ViewSwitch
      label={label}
      value={layouts.mode}
      onChange={layouts.setMode}
      options={[...layouts.modes].sort((left, right) => (left.key === CARDS ? -1 : right.key === CARDS ? 1 : 0)).map((mode) => ({ value: mode.key, label: mode.label, icon: LAYOUT_ICONS[mode.key] }))}
    />
  );
  useTableInCatalog(tableId, session);
  return (
    <DataTable<TRow>
      data={rows}
      columns={columns}
      rowKey={rowKey}
      features={features}
      tableLabel={label}
      locale={i18n.language}
      dir={dir}
      density="compact"
      paginationMode="infinite"
      toolbarSlots={{ start: title, end: layoutSwitch }}
      classNames={TABLE_CLASSES}
      {...(card === undefined ? {} : { renderCard: (row: TRow) => card(row) })}
      {...(labels === undefined ? {} : { labels })}
      {...(onRowClick === undefined ? {} : { onRowClick })}
    />
  );
};
