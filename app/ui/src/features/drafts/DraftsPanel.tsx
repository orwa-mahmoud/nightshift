import { useListColumns } from "@shared/table/list-columns";
import { ACTION_KINDS } from "@contracts/catalog";
import { SESSION_PURPOSES } from "@contracts/chat";
import { DESTINATION_KINDS } from "@contracts/delegation";
import type { Draft, DraftsResponse, LabelsResponse } from "@contracts/drafts";
import { DRAFT_STATES } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { toggled } from "@core/lists";
import type { ColumnInput } from "@adapttable/mantine";
import { Alert, Checkbox, Stack } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { enumOf } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useProjectSession } from "@shared/chat/use-project-session";
import { NamedRecordGone } from "@shared/delegation/NamedRecordGone";
import { NAMED, useNamedRecord } from "@shared/delegation/use-named-record";
import { useFormat } from "@shared/format";
import { priorityRank, useLabels } from "@shared/labels/use-labels";
import type { RecordEntry } from "@shared/records/RecordReader";
import { READER_SURFACES, RecordReader } from "@shared/records/RecordReader";
import { CatalogTable } from "@shared/table/CatalogTable";
import { wordsCell } from "@shared/table/cells";
import { PageAction, PagePrimary } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { StateView, type ViewState } from "@shared/ui/StateView";
import { IconBrandGithub, IconNotes, IconFilterOff } from "@tabler/icons-react";
import { type ReactNode, useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useDrafts } from "./api";
import { DraftCard } from "./DraftCard";
import { DraftDialogs, type Over } from "./DraftDialogs";
import { DraftFilters } from "./DraftFilters";
import { DraftTools } from "./DraftTools";
import { PickedDrafts } from "./PickedDrafts";
import { useDraftFilter } from "./use-draft-filter";
import { DraftBadges, DraftView, waitsFor } from "./DraftView";
import { ImportIssues } from "./ImportIssues";
import { Orders } from "./Orders";
import { DRAFT_ACTIONS } from "./DraftActions";
import { type Leaving, Went } from "./Went";
import { plainWords } from "@shared/markdown/parse";

const NOTHING: DraftsResponse = { drafts: [], orders: [], ordersPath: "" };

const titleCell = wordsCell((draft: Draft) => draft.title, 220);
const badgesCell = (labels: LabelsResponse, rankOf: (draft: Draft) => ((priority: string) => void) | undefined) => (draft: Draft) => <DraftBadges draft={draft} labels={labels} onPriority={rankOf(draft)} />;

/** What did not go through for a draft, a line each. */
const Problems = ({ messages }: Readonly<{ messages: readonly string[] }>) => messages.map((message) => <StateView key={message} state={{ kind: "failed", message }} />);

/** A project's drafts and ideas: what is known and waits for a later shift, each one read, ranked, changed, planned or dropped. Hunt's timed orders sit below. */
export const DraftsPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const drafts = useDrafts(projectId);
  const labels = useLabels(projectId);
  const { drafts: every, orders, ordersPath } = drafts.data ?? NOTHING;
  const filter = useDraftFilter(every);
  const { shown } = filter;
  const [openKey, setOpenKey] = useState<string | null>(null);
  const [importing, setImporting] = useState(false);
  const [over, setOver] = useState<Over | null>(null);
  const [chosen, setChosen] = useState<readonly string[]>([]);
  /** The drafts that just went into a plan or were dropped, until the person closes the line that says so. */
  const [leaving, setLeaving] = useState<Leaving | null>(null);
  const picked = chosen.flatMap((id) => every.find((draft) => draft.id === id && draft.state === DRAFT_STATES.open) ?? []);
  const { start, failure } = useProjectSession(projectId, SESSION_PURPOSES.plan, t("workOut.needsAgent"));
  const reopening = useActionClick(DRAFT_ACTIONS.move, (draft) => { left("open", [draft as Draft]); });
  const ranking = useActionClick(DRAFT_ACTIONS.save);
  const { send: sendRank } = ranking;
  /** Changes a waiting draft's priority where it is listed or read. */
  const rankOf = useCallback((draft: Draft) => (draft.state === DRAFT_STATES.open ? (priority: string) => { sendRank({ projectId, draftId: draft.id, priority }); } : undefined), [projectId, sendRank]);

  const letGo = useNamedRecord((kind, id, next) => {
    if (kind !== DESTINATION_KINDS.draft) return NAMED.unread;
    const draft = every.find((candidate) => candidate.id === id);
    if (draft === undefined) return drafts.isSuccess && !drafts.isFetching ? NAMED.gone : NAMED.unread;
    filter.listIn(next, draft);
    setOpenKey(id);
    return NAMED.opened;
  });

  const ids = every.map((draft) => draft.id);
  useAction(
    () => ({
      descriptor: {
        key: "draft.open",
        kind: ACTION_KINDS.navigate,
        description: "Open a draft or an idea of the project, to read it whole.",
        arguments: { type: "object", properties: { draftId: { type: "string", enum: enumOf(ids), description: "The draft." } }, required: ["draftId"], additionalProperties: false },
      },
      isAvailable: () => ids.length > 0,
      run: (args) => {
        const draft = every.find((candidate) => candidate.id === args.draftId);
        if (draft === undefined) return null;
        if (!filter.holds(draft)) filter.show(draft.state);
        setOpenKey(draft.id);
        return draft;
      },
    }),
    [every, filter.state],
  );

  const choose = useCallback((id: string, on: boolean) => { setChosen((now) => toggled(now, id, on)); }, []);
  const workOutMessage = useCallback((draft: Draft) => t("workOut.message", { title: draft.title, id: draft.id, path: draft.path }), [t]);

  const actionsOf = useCallback(
    (draft: Draft): ReactNode => (
      <DraftTools
        draft={draft}
        workOut={{ blocked: start.isPending, busy: start.isPending && start.variables === workOutMessage(draft), run: () => { start.mutate(workOutMessage(draft)); } }}
        reopen={{ blocked: false, busy: reopening.pending && reopening.sent?.draftId === draft.id, run: () => { reopening.send({ projectId, draftId: draft.id, move: "reopen" }); } }}
        onOver={setOver}
      />
    ),
    [projectId, reopening, start, workOutMessage],
  );

  const pick = useCallback(
    (draft: Draft) =>
      draft.state === DRAFT_STATES.open && (
        <Checkbox size="sm" aria-label={t("pick.one", { title: plainWords(draft.title) })} checked={chosen.includes(draft.id)} onClick={(event) => { event.stopPropagation(); }} onChange={(event) => { choose(draft.id, event.currentTarget.checked); }} />
      ),
    [choose, chosen, t],
  );
  const card = useCallback(
    (draft: Draft) => <DraftCard draft={draft} drafts={every} labels={labels} onPriority={rankOf(draft)} pick={pick(draft)} actions={actionsOf(draft)} />,
    [actionsOf, every, labels, pick, rankOf],
  );

  const shared = useListColumns();
  const columns = useMemo<ColumnInput<Draft>[]>(
    () => [
      { key: "pick", header: t("columns.pick"), accessor: pick },
      { key: "title", header: shared.name, sortable: true, accessor: titleCell },
      { key: "priority", header: t("columns.labels"), sortable: true, sortValue: (draft) => priorityRank(labels.priorities, draft.priority), accessor: badgesCell(labels, rankOf) },
      { key: "after", header: t("columns.after"), sortable: true, sortValue: (draft) => format.names(waitsFor(draft, every).map((other) => other.title)) || null, accessor: wordsCell((draft) => format.names(waitsFor(draft, every).map((other) => other.title))) },
      shared.created({ at: (draft) => draft.created }),
      shared.updated({ at: (draft) => draft.updated }),
      { key: "actions", header: tCommon("columns.actions"), accessor: actionsOf },
    ],
    [actionsOf, every, format, labels, pick, rankOf, shared, t, tCommon],
  );

  /** Why the last thing pressed for a draft did not go through; said in its reader too, which covers the page. */
  const problemsOf = useCallback(
    (draft: Draft): readonly string[] =>
      [start.variables === workOutMessage(draft) ? failure : null, reopening.sent?.draftId === draft.id ? reopening.problem : null, ranking.sent?.draftId === draft.id ? ranking.problem : null].filter((problem) => problem !== null),
    [failure, ranking.problem, ranking.sent, reopening.problem, reopening.sent, start.variables, workOutMessage],
  );
  const entries = useMemo<readonly RecordEntry[]>(
    () => shown.map((draft) => ({
      key: draft.id,
      title: draft.title,
      filePath: draft.path,
      render: () => <DraftView draft={draft} drafts={every} labels={labels} projectId={projectId} onOpen={setOpenKey} onPriority={rankOf(draft)} actions={<>{actionsOf(draft)}<Problems messages={problemsOf(draft)} /></>} />,
    })),
    [actionsOf, every, labels, problemsOf, projectId, rankOf, shown],
  );
  const write = () => { setOver({ kind: "edit", draft: null }); };
  /** Says where drafts went, in view: the reader closes when it shows one that left the list. */
  const left = (to: Leaving["to"], drafts: readonly Draft[]) => {
    const moved = drafts.map((draft) => draft.id);
    setOpenKey((now) => (now !== null && moved.includes(now) ? null : now));
    setChosen((now) => now.filter((id) => !moved.includes(id)));
    setLeaving({ to, drafts: moved });
  };
  /** Shows the list the drafts that just moved are in now; null while it is shown already. */
  const seeLeft = (to: Leaving["to"]): (() => void) | null => {
    // A closed one is in none of the lists.
    if (to === "closed") return null;
    const holds = to === "dropped" ? DRAFT_STATES.dropped : DRAFT_STATES.open;
    if (filter.shows(holds)) return null;
    return () => {
      setLeaving(null);
      filter.show(holds);
    };
  };
  /** Why the list shows none: the filter hides them, nothing waits yet, or none is in that state. */
  const nothing = (): ViewState => {
    if (filter.isLabelled && every.some(filter.holds)) {
      return { kind: "empty", icon: IconFilterOff, message: t("emptyHidden"), action: { label: t("showAll"), onClick: filter.clear } };
    }
    if (every.length === 0 || filter.state === DRAFT_STATES.open) return { kind: "empty", icon: IconNotes, title: t("emptyTitle"), message: t("empty"), action: { label: t("new"), onClick: write } };
    return { kind: "empty", message: t("emptyFound"), action: { label: t("showAll"), onClick: filter.clear } };
  };

  return (
    <Stack gap="md">
      <NamedRecordGone letGo={letGo} />
      <PagePrimary label={t("new")} onClick={write} />
      <PageAction label={t("issues.title")} icon={<IconBrandGithub size={16} />} onClick={() => { setImporting(true); }} />
      <DraftFilters filter={filter} drafts={every} labels={labels} />
      {(picked.length > 0 || shown.some((draft) => draft.state === DRAFT_STATES.open)) && (
        <PickedDrafts
          drafts={picked}
          onClear={() => { setChosen([]); }}
          onDrop={() => { setOver({ kind: "drop", drafts: picked }); }}
          onPlan={() => { setOver({ kind: "plan", drafts: picked }); }}
        />
      )}
      {leaving !== null && (
        <Went
          projectId={projectId}
          leaving={leaving}
          drafts={every}
          onSee={seeLeft(leaving.to)}
          onClose={() => { setLeaving(null); }}
        />
      )}
      {[failure, reopening.problem, ranking.problem].filter((problem) => problem !== null).map((problem) => (
        <Alert key={problem} color="red" variant="light" role="alert">
          {problem}
        </Alert>
      ))}
      <QueryState isPending={drafts.isPending} error={drafts.error} hasData={drafts.data !== undefined} onRetry={() => void drafts.refetch()}>
        {shown.length === 0 ? (
          <StateView state={nothing()} />
        ) : (
          <CatalogTable<Draft> tableId={`drafts-${projectId}`} label={t("table")} rows={shown} rowKey={(draft) => draft.id} onRowClick={(draft) => { setOpenKey(draft.id); }} columns={columns} card={card} choosing={{ all: shown.filter((draft) => draft.state === DRAFT_STATES.open).map((draft) => draft.id), chosen, onChange: setChosen }} />
        )}
        <Orders projectId={projectId} orders={orders} path={ordersPath} />
      </QueryState>
      <RecordReader projectId={projectId} entries={entries} openKey={openKey} onOpen={setOpenKey} surface={READER_SURFACES.dialog} />
      {importing && (
        <ImportIssues
          projectId={projectId}
          onClose={() => { setImporting(false); }}
          onAdded={(titles) => {
            setImporting(false);
            setLeaving({ to: "imported", drafts: titles });
          }}
        />
      )}
      <DraftDialogs
        projectId={projectId}
        over={over}
        drafts={every}
        labels={labels}
        onClose={() => { setOver(null); }}
        onLeft={left}
        onClosed={(draft) => {
          setOpenKey(null);
          choose(draft.id, false);
          setLeaving({ to: "closed", drafts: [draft.id], shiftId: draft.archivedShift });
        }}
      />
    </Stack>
  );
};
