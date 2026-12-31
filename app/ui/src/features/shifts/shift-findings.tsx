import type { ColumnInput } from "@adapttable/mantine";
import type { ShiftDetail, ShiftItem, SnagEntry } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Anchor, Group, Stack } from "@mantine/core";
import { type ProjectFinding, useFindingsOf } from "@shared/findings/api";
import { CloseDialog } from "@shared/findings/CloseDialog";
import { FindingCard, FindingStateBadge, FindingView } from "@shared/findings/FindingCard";
import { FindingDeeds } from "@shared/findings/FindingDeeds";
import { findingState } from "@shared/findings/state";
import { useFormat } from "@shared/format";
import { plainWords } from "@shared/markdown/parse";
import { recordLinks } from "@shared/records/paths";
import type { RecordEntry } from "@shared/records/RecordReader";
import { READER_SURFACES, RecordReader } from "@shared/records/RecordReader";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardGrid, ListCard } from "@shared/table/CardTitle";
import { lineCell, nameCell, wordsCell } from "@shared/table/cells";
import { useListColumns } from "@shared/table/list-columns";
import { StateView } from "@shared/ui/StateView";
import { type ReactNode, useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { itemsNamed } from "./item-records";
import type { ListView } from "./list-view";

/** The items a finding was found on, each opening its own window. */
const FoundOn = ({ entry, items, onOpenItem }: Readonly<{ entry: SnagEntry; items: readonly ShiftItem[]; onOpenItem: (itemId: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const named = itemsNamed(entry, items);
  if (named.length === 0) return null;
  return (
    <Group gap="sm" style={{ position: "relative", zIndex: 1 }}>
      {named.map(({ id, number, title }) => (
        <Anchor key={id} component="button" type="button" size="xs" ta="start" onClick={(event) => { event.stopPropagation(); onOpenItem(id); }}>
          {t("floor.item", { number })} · <bdi>{plainWords(title)}</bdi>
        </Anchor>
      ))}
    </Group>
  );
};

const NO_ENTRIES: readonly SnagEntry[] = [];

interface Props {
  readonly projectId: string;
  readonly shift: ShiftDetail;
  /** The findings to show; every one the shift recorded when left out. */
  readonly only?: readonly SnagEntry[];
  /** Opens the item a finding names; left out where the list stands in that item's own window. */
  readonly onOpenItem?: ((itemId: string) => void) | undefined;
  /** Cards or a table, when the page chooses; left out, the list stays cards. */
  readonly layout?: ListView;
  readonly onLayout?: (view: string) => void;
}

/** A cell of how a finding stands. */
const stateCell = (entry: SnagEntry): ReactNode => <FindingStateBadge disposition={entry.disposition} />;

/** The findings of a shift on the project's own finding cards, or as a table. Each opens in the window the project's page opens, with its actions while it is open. */
export const ShiftFindings = ({ projectId, shift, only, onOpenItem, layout, onLayout }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tFindings } = useTranslation(NAMESPACES.findings);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const shared = useListColumns();
  const entries = only ?? shift.snags?.entries ?? NO_ENTRIES;
  const logPath = shift.snags?.path ?? null;
  const [openKey, setOpenKey] = useState<string | null>(null);
  const [closing, setClosing] = useState<ProjectFinding | null>(null);
  // Only a finding the project still has open takes an answer: one that was filed or carried on is read here.
  const { findings } = useFindingsOf(projectId);
  const open = useMemo(() => new Map(findings.map((finding) => [finding.id, finding])), [findings]);
  const place = useCallback((entry: SnagEntry): ReactNode => (onOpenItem === undefined ? null : <FoundOn entry={entry} items={shift.items} onOpenItem={onOpenItem} />), [onOpenItem, shift.items]);
  const deeds = useCallback(
    (entry: SnagEntry): ReactNode => {
      const finding = entry.disposition === null ? open.get(entry.id) : undefined;
      return finding === undefined ? null : <FindingDeeds finding={finding} onClose={() => { setClosing(finding); }} />;
    },
    [open],
  );
  const card = useCallback((entry: SnagEntry) => <FindingCard finding={entry} place={place(entry)} actions={deeds(entry)} />, [place, deeds]);
  const stateWords = useCallback(
    (entry: SnagEntry): string => {
      const state = findingState(entry.disposition);
      return tFindings(state === "open" || state === "settled" ? `state.${state}` : `disposition.${state}`);
    },
    [tFindings],
  );
  const columns = useMemo<ColumnInput<SnagEntry>[]>(
    () => [
      { key: "title", header: shared.name, sortable: true, sortValue: (entry) => entry.title, accessor: nameCell((entry: SnagEntry) => entry.title) },
      { key: "state", header: t("listColumns.state"), sortable: true, sortValue: stateWords, accessor: stateCell },
      { key: "evidence", header: tFindings("columns.evidence"), sortable: true, sortValue: (entry) => entry.evidence || null, accessor: wordsCell((entry: SnagEntry) => entry.evidence, 240) },
      { key: "settled", header: tFindings("view.done"), sortable: true, sortValue: (entry) => entry.disposition ?? null, accessor: wordsCell((entry: SnagEntry) => entry.disposition ?? "", 160) },
      ...(onOpenItem === undefined ? [] : [{ key: "items", header: t("listColumns.item"), sortable: true, sortValue: (entry: SnagEntry) => itemsNamed(entry, shift.items)[0]?.number ?? null, accessor: place }]),
      shared.created({ at: (entry) => entry.day, cell: lineCell((entry: SnagEntry) => (entry.day === "" ? "" : format.calendarDate(entry.day))) }),
      { key: "actions", header: tCommon("columns.actions"), accessor: deeds },
    ],
    [deeds, format, onOpenItem, place, shared, shift.items, stateWords, t, tCommon, tFindings],
  );
  const records = useMemo<readonly RecordEntry[]>(
    () =>
      entries.map((entry) => ({
        key: entry.id,
        title: entry.title,
        // One that is still a line of the log has no file of its own to open.
        filePath: entry.path === logPath ? null : entry.path,
        render: () => <FindingView finding={entry} place={place(entry)} links={recordLinks(projectId, entry.path)} actions={deeds(entry)} />,
      })),
    [entries, logPath, place, deeds, projectId],
  );
  if (entries.length === 0) return <StateView state={{ kind: "empty", message: t("noFindings") }} />;
  const kept = onLayout === undefined ? {} : { onLayout };
  return (
    <Stack gap="sm" data-testid="shift-findings">
      {layout === undefined ? (
        <CardGrid wide>
          {entries.map((entry) => (
            <ListCard key={entry.id} onOpen={() => { setOpenKey(entry.id); }}>
              {card(entry)}
            </ListCard>
          ))}
        </CardGrid>
      ) : (
        <CatalogTable<SnagEntry>
          tableId={`shift-findings-${shift.id}`}
          label={t("sections.snags")}
          rows={entries}
          rowKey={(entry) => entry.id}
          onRowClick={(entry) => { setOpenKey(entry.id); }}
          columns={columns}
          card={card}
          toolsIn="list"
          layout={layout}
          {...kept}
        />
      )}
      <RecordReader projectId={projectId} entries={records} openKey={openKey} onOpen={setOpenKey} surface={READER_SURFACES.dialog} />
      {closing !== null && <CloseDialog findings={[closing]} open={findings} onClose={() => { setClosing(null); }} onDone={() => undefined} />}
    </Stack>
  );
};
