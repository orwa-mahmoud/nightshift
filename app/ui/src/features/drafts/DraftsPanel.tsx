import { ACTION_KINDS } from "@contracts/catalog";
import { SESSION_PURPOSES } from "@contracts/chat";
import { DESTINATION_KINDS } from "@contracts/delegation";
import type { Draft, DraftsResponse, DraftState, LabelsResponse } from "@contracts/drafts";
import { DRAFT_KINDS, DRAFT_STATES } from "@contracts/drafts";
import { ITEM_CLOSINGS, type ItemClosing } from "@contracts/punch-list";
import { NAMESPACES } from "@core/constants";
import { toggled } from "@core/lists";
import type { ColumnInput } from "@adapttable/mantine";
import { Alert, Button, Checkbox, Chip, Group, Input, Menu, Stack, Text } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { enumOf } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useProjectSession } from "@shared/chat/use-project-session";
import { useNamedRecord } from "@shared/delegation/use-named-record";
import { useFormat } from "@shared/format";
import { LabelFilters } from "@shared/labels/LabelFilters";
import { keysOf, keysText, type LabelFilter, matchesLabels, priorityRank, useLabels } from "@shared/labels/use-labels";
import { InlineText } from "@shared/markdown/InlineText";
import { readableMarkdown } from "@shared/ui/readable-markdown";
import type { RecordEntry } from "@shared/records/RecordReader";
import { READER_SURFACES, RecordReader } from "@shared/records/RecordReader";
import { CardTitle } from "@shared/table/CardTitle";
import { CatalogTable } from "@shared/table/CatalogTable";
import { lineCell, wordsCell } from "@shared/table/cells";
import { FilterPopover, ShapeTools } from "@shared/table/TableTools";
import { InPageBar, PageAction, PagePrimary } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { StateView, type ViewState } from "@shared/ui/StateView";
import { IconArchive, IconArrowBackUp, IconBan, IconBrandGithub, IconBulb, IconCheck, IconClipboardPlus, IconFileDescription, IconMessagePlus, IconPencil } from "@tabler/icons-react";
import { type ReactNode, useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useAddressParams } from "@shared/hooks/use-address-params";
import { useDrafts } from "./api";
import { CloseDialog } from "./CloseDialog";
import { DraftEditor } from "./DraftEditor";
import { DraftBadges, DraftView, waitsFor } from "./DraftView";
import { DropDialog } from "./DropDialog";
import { ImportIssues } from "./ImportIssues";
import { MoreMenu } from "./MoreMenu";
import { Orders } from "./Orders";
import { ToPlanDialog } from "./ToPlanDialog";
import { DRAFT_ACTIONS } from "./DraftActions";
import { type Leaving, Went } from "./Went";

const ALL_STATES = "all";
type StateChoice = DraftState | typeof ALL_STATES;
const STATE_CHOICES: readonly StateChoice[] = [DRAFT_STATES.open, DRAFT_STATES.planned, DRAFT_STATES.dropped, ALL_STATES];
/** The list's state in the page's address; left out for the ones that wait. */
const STATE_PARAM = "state";
/** The priorities and the tags the list is narrowed to. */
const LABEL_PARAMS = { priorities: "priority", tags: "tags" } as const;

const NOTHING: DraftsResponse = { drafts: [], orders: [], ordersPath: "" };

const titleCell = wordsCell((draft: Draft) => draft.title, 220);
const badgesCell = (labels: LabelsResponse, rankOf: (draft: Draft) => ((priority: string) => void) | undefined) => (draft: Draft) => <DraftBadges draft={draft} labels={labels} onPriority={rankOf(draft)} />;

const LINE_MARKER = /^\s*(?:[-*+>]|#+|\d+\.)\s+/;

/** The first line of what a draft holds, without the mark of its list or heading; empty when it holds only its title. */
const firstLine = (body: string): string => readableMarkdown(body).split("\n").map((line) => line.replace(LINE_MARKER, "").trim()).find((line) => line !== "") ?? "";

/** The ways to close a draft on the archived shift it came from. */
const CLOSINGS = [
  { closing: ITEM_CLOSINGS.alreadyDone, icon: IconCheck },
  { closing: ITEM_CLOSINGS.notNeeded, icon: IconBan },
] as const;

/** What is open over the list: a draft being written or changed, or drafts on their way to a plan, out of the list or to the shift they came from. */
type Over = { readonly kind: "close"; readonly draft: Draft; readonly closing: ItemClosing } | { readonly kind: "edit"; readonly draft: Draft | null } | { readonly kind: "plan"; readonly drafts: readonly Draft[] } | { readonly kind: "drop"; readonly drafts: readonly Draft[] };

/** A project's drafts and ideas: what is known and waits for a later shift, each one read, ranked, changed, planned or dropped. Hunt's timed orders sit below. */
export const DraftsPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const { t: tCommon } = useTranslation();
  const { t: tShifts } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const drafts = useDrafts(projectId);
  const labels = useLabels(projectId);
  const { drafts: every, orders, ordersPath } = drafts.data ?? NOTHING;
  const [params, setParams] = useAddressParams();
  const state = STATE_CHOICES.find((choice) => choice === params.get(STATE_PARAM)) ?? DRAFT_STATES.open;
  const show = (next: StateChoice) => {
    setParams((now) => {
      const changed = new URLSearchParams(now);
      if (next === DRAFT_STATES.open) changed.delete(STATE_PARAM);
      else changed.set(STATE_PARAM, next);
      return changed;
    }, { replace: true });
  };
  const [wantedPriorities, wantedTags] = [params.get(LABEL_PARAMS.priorities) ?? "", params.get(LABEL_PARAMS.tags) ?? ""];
  const filter = useMemo<LabelFilter>(() => ({ priorities: keysOf(wantedPriorities), tags: keysOf(wantedTags) }), [wantedPriorities, wantedTags]);
  const narrow = (next: LabelFilter) => {
    setParams((now) => {
      const changed = new URLSearchParams(now);
      for (const [name, param] of Object.entries(LABEL_PARAMS) as [keyof LabelFilter, string][]) {
        if (next[name].length === 0) changed.delete(param);
        else changed.set(param, keysText(next[name]));
      }
      return changed;
    }, { replace: true });
  };
  const shown = useMemo(() => every.filter((draft) => (state === ALL_STATES || draft.state === state) && matchesLabels(draft, filter)), [every, filter, state]);
  const [openKey, setOpenKey] = useState<string | null>(null);
  const [importing, setImporting] = useState(false);
  const [over, setOver] = useState<Over | null>(null);
  const [chosen, setChosen] = useState<readonly string[]>([]);
  /** The drafts that just went into a plan or were dropped, until the person closes the line that says so. */
  const [leaving, setLeaving] = useState<Leaving | null>(null);
  const picked = chosen.flatMap((id) => every.find((draft) => draft.id === id && draft.state === DRAFT_STATES.open) ?? []);
  const { start, failure } = useProjectSession(projectId, SESSION_PURPOSES.plan, t("workOut.needsAgent"));
  const reopening = useActionClick(DRAFT_ACTIONS.move, (draft) => { setLeaving({ to: "open", drafts: [(draft as Draft).id] }); });
  const ranking = useActionClick(DRAFT_ACTIONS.save);
  const { send: sendRank } = ranking;
  /** Changes a waiting draft's priority where it is listed or read. */
  const rankOf = useCallback((draft: Draft) => (draft.state === DRAFT_STATES.open ? (priority: string) => { sendRank({ projectId, draftId: draft.id, priority }); } : undefined), [projectId, sendRank]);

  useNamedRecord((kind, id, next) => {
    const draft = kind === DESTINATION_KINDS.draft ? every.find((candidate) => candidate.id === id) : undefined;
    if (draft === undefined) return false;
    if (draft.state !== state && state !== ALL_STATES) next.set(STATE_PARAM, draft.state);
    setOpenKey(id);
    return true;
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
        if (state !== ALL_STATES && draft.state !== state) show(draft.state);
        setOpenKey(draft.id);
        return draft;
      },
    }),
    [every.map((draft) => `${draft.id} ${draft.state}`).join("|"), state],
  );

  const choose = useCallback((id: string, on: boolean) => { setChosen((now) => toggled(now, id, on)); }, []);
  const workOutMessage = useCallback((draft: Draft) => t("workOut.message", { title: draft.title, id: draft.id, path: draft.path }), [t]);

  /** What can be done with a draft where it is listed or read. */
  const actionsOf = useCallback(
    (draft: Draft): ReactNode => {
      // One a plan took is worked there; any other from an archived shift can be closed on that shift.
      const closings = draft.archivedShift === null || draft.state === DRAFT_STATES.planned ? [] : CLOSINGS;
      const closingItems = closings.map(({ closing, icon: Icon }) => (
        <Menu.Item key={closing} leftSection={<Icon size={16} />} onClick={() => { setOver({ kind: "close", draft, closing }); }}>
          {tShifts(`closings.${closing}`)}
        </Menu.Item>
      ));
      if (draft.state !== DRAFT_STATES.open) {
        return (
          <Group gap={6} wrap="nowrap" onClick={(event) => { event.stopPropagation(); }}>
            <Button size="xs" variant="light" leftSection={<IconArrowBackUp size={14} />} loading={reopening.pending && reopening.sent?.draftId === draft.id} onClick={() => { reopening.send({ projectId, draftId: draft.id, move: "reopen" }); }}>
              {t("actions.reopen")}
            </Button>
            {closingItems.length > 0 && <MoreMenu draft={draft}>{closingItems}</MoreMenu>}
          </Group>
        );
      }
      const idea = draft.kind === DRAFT_KINDS.idea;
      const plan = { icon: IconClipboardPlus, label: t("actions.toPlan"), blocked: false, busy: false, run: () => { setOver({ kind: "plan", drafts: [draft] }); } };
      const work = { icon: IconMessagePlus, label: t("actions.workOut"), blocked: start.isPending, busy: start.isPending && start.variables === workOutMessage(draft), run: () => { start.mutate(workOutMessage(draft)); } };
      // An idea is worked out before it is planned, so that comes first for it.
      const [first, second] = idea ? [work, plan] : [plan, work];
      return (
        <Group gap={6} wrap="nowrap" onClick={(event) => { event.stopPropagation(); }}>
          <Button size="xs" variant="light" leftSection={<first.icon size={14} />} loading={first.busy} disabled={first.blocked} onClick={first.run}>
            {first.label}
          </Button>
          <MoreMenu draft={draft}>
            <Menu.Item leftSection={<IconPencil size={16} />} onClick={() => { setOver({ kind: "edit", draft }); }}>
              {t("actions.edit")}
            </Menu.Item>
            <Menu.Item leftSection={<second.icon size={16} />} disabled={second.blocked} onClick={second.run}>
              {second.label}
            </Menu.Item>
            <Menu.Item leftSection={<IconArchive size={16} />} onClick={() => { setOver({ kind: "drop", drafts: [draft] }); }}>
              {t("actions.drop")}
            </Menu.Item>
            {closingItems}
          </MoreMenu>
        </Group>
      );
    },
    [projectId, reopening, start, t, tShifts, workOutMessage],
  );

  const pick = useCallback(
    (draft: Draft) =>
      draft.state === DRAFT_STATES.open && (
        <Checkbox size="sm" aria-label={t("pick.one", { title: draft.title })} checked={chosen.includes(draft.id)} onClick={(event) => { event.stopPropagation(); }} onChange={(event) => { choose(draft.id, event.currentTarget.checked); }} />
      ),
    [choose, chosen, t],
  );
  const waits = useCallback(
    (draft: Draft) => {
      const first = waitsFor(draft, every);
      return first.length === 0 ? null : t("waitsFor", { titles: first.map((other) => other.title).join(", ") });
    },
    [every, t],
  );

  const card = useCallback(
    (draft: Draft) => (
      <Stack gap="xs" data-testid="draft-card" data-draft={draft.id}>
        <Group gap={8} wrap="nowrap" align="flex-start" justify="space-between">
          <Group gap={8} wrap="nowrap" align="flex-start" style={{ flex: 1, minWidth: 0 }}>
            {draft.kind === DRAFT_KINDS.idea ? <IconBulb size={18} color="var(--mantine-color-yellow-6)" style={{ flex: "none", marginTop: 2 }} /> : <IconFileDescription size={18} color="var(--mantine-primary-color-filled)" style={{ flex: "none", marginTop: 2 }} />}
            <CardTitle fw={600} lineClamp={3}>
              <InlineText text={draft.title} />
            </CardTitle>
          </Group>
          {pick(draft)}
        </Group>
        <DraftBadges draft={draft} labels={labels} onPriority={rankOf(draft)} />
        {firstLine(draft.body) !== "" && (
          <Text size="sm" lineClamp={2}>
            <InlineText text={firstLine(draft.body)} />
          </Text>
        )}
        {waits(draft) !== null && (
          <Text size="xs" lineClamp={2} data-testid="waits-for">
            {waits(draft)}
          </Text>
        )}
        <Text size="xs" c="dimmed">
          {t("created", { when: format.dateTime(draft.created) })}
        </Text>
        {actionsOf(draft)}
      </Stack>
    ),
    [actionsOf, format, labels, pick, rankOf, t, waits],
  );

  const columns = useMemo<ColumnInput<Draft>[]>(
    () => [
      { key: "pick", header: t("columns.pick"), accessor: pick },
      { key: "title", header: t("columns.title"), sortable: true, accessor: titleCell },
      { key: "priority", header: t("columns.labels"), sortable: true, sortValue: (draft) => priorityRank(labels.priorities, draft.priority), accessor: badgesCell(labels, rankOf) },
      { key: "after", header: t("columns.after"), accessor: wordsCell((draft) => waitsFor(draft, every).map((other) => other.title).join(", ")) },
      { key: "created", header: t("columns.created"), sortable: true, accessor: lineCell((draft) => format.dateTime(draft.created)) },
      { key: "actions", header: tCommon("columns.actions"), accessor: actionsOf },
    ],
    [actionsOf, every, format, labels, pick, rankOf, t, tCommon],
  );

  const entries = useMemo<readonly RecordEntry[]>(
    () => shown.map((draft) => ({
      key: draft.id,
      title: draft.title,
      filePath: draft.path,
      render: () => <DraftView draft={draft} drafts={every} labels={labels} projectId={projectId} onOpen={setOpenKey} onPriority={rankOf(draft)} actions={actionsOf(draft)} />,
    })),
    [actionsOf, every, labels, projectId, rankOf, shown],
  );
  const write = () => { setOver({ kind: "edit", draft: null }); };
  const close = () => { setOver(null); };
  const left = (to: Leaving["to"], drafts: readonly Draft[]) => {
    const moved = drafts.map((draft) => draft.id);
    setChosen((now) => now.filter((id) => !moved.includes(id)));
    setLeaving({ to, drafts: moved });
  };
  /** Shows the list the drafts that just moved are in now; null while it is shown already. */
  const seeLeft = (to: Leaving["to"]): (() => void) | null => {
    // A closed one is in none of the lists.
    if (to === "closed") return null;
    const holds = to === "dropped" ? DRAFT_STATES.dropped : DRAFT_STATES.open;
    if (state === holds || state === ALL_STATES) return null;
    return () => {
      setLeaving(null);
      show(holds);
    };
  };
  const isNarrowed = filter.priorities.length + filter.tags.length > 0;
  /** Why the list shows none: the filter hides them, nothing waits yet, or none is in that state. */
  const nothing = (): ViewState => {
    if (isNarrowed && every.some((draft) => state === ALL_STATES || draft.state === state)) {
      return { kind: "empty", message: t("emptyHidden"), action: { label: t("showAll"), onClick: () => { narrow({ priorities: [], tags: [] }); } } };
    }
    if (every.length === 0 || state === DRAFT_STATES.open) return { kind: "empty", message: t("empty"), action: { label: t("new"), onClick: write } };
    return { kind: "empty", message: t("emptyFound"), action: { label: t("showAll"), onClick: () => { show(DRAFT_STATES.open); } } };
  };

  return (
    <Stack gap="md">
      <PagePrimary label={t("new")} onClick={write} />
      <PageAction label={t("issues.title")} icon={<IconBrandGithub size={16} />} onClick={() => { setImporting(true); }} />
      <InPageBar slot="tools">
        <ShapeTools>
          <FilterPopover active={isNarrowed || state !== DRAFT_STATES.open}>
            <Stack gap="sm" w={260}>
              <Input.Wrapper label={t("filter")} labelElement="div">
                <Chip.Group value={state} onChange={(value) => { show(STATE_CHOICES.find((choice) => choice === value) ?? DRAFT_STATES.open); }}>
                  <Group gap={6} role="group" aria-label={t("filter")}>
                    {STATE_CHOICES.map((choice) => (
                      <Chip key={choice} value={choice} size="sm" variant="light">
                        {t(`state.${choice}`)}
                      </Chip>
                    ))}
                  </Group>
                </Chip.Group>
              </Input.Wrapper>
              <LabelFilters labels={labels} records={every} filter={filter} onChange={narrow} />
            </Stack>
          </FilterPopover>
        </ShapeTools>
      </InPageBar>
      {/* The room for what is chosen is kept while a draft can be, so choosing one never moves the list under the pointer. */}
      {(picked.length > 0 || shown.some((draft) => draft.state === DRAFT_STATES.open)) && (
        <Group justify="flex-end" gap="xs" mih={32}>
          {picked.length > 0 && (
            <Group gap="xs" data-testid="picked">
              <Text size="sm">{t("pick.count", { number: picked.length })}</Text>
              <Button size="compact-sm" variant="subtle" onClick={() => { setChosen([]); }}>
                {t("pick.clear")}
              </Button>
              <Button size="compact-sm" variant="light" leftSection={<IconArchive size={14} />} onClick={() => { setOver({ kind: "drop", drafts: picked }); }}>
                {t("actions.drop")}
              </Button>
              <Button size="compact-sm" leftSection={<IconClipboardPlus size={14} />} onClick={() => { setOver({ kind: "plan", drafts: picked }); }}>
                {t("actions.toPlan")}
              </Button>
            </Group>
          )}
        </Group>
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
          <CatalogTable<Draft> tableId={`drafts-${projectId}`} label={t("table")} rows={shown} rowKey={(draft) => draft.id} onRowClick={(draft) => { setOpenKey(draft.id); }} columns={columns} card={card} />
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
      {over?.kind === "edit" && <DraftEditor projectId={projectId} draft={over.draft} drafts={every} labels={labels} onClose={close} />}
      {over?.kind === "plan" && <ToPlanDialog projectId={projectId} chosen={over.drafts} drafts={every} onClose={close} onDone={() => { left("planned", over.drafts); }} />}
      {over?.kind === "close" && (
        <CloseDialog
          projectId={projectId}
          draft={over.draft}
          closing={over.closing}
          onClose={close}
          onDone={() => {
            setOpenKey(null);
            choose(over.draft.id, false);
            setLeaving({ to: "closed", drafts: [over.draft.id], shiftId: over.draft.archivedShift });
          }}
        />
      )}
      {over?.kind === "drop" && <DropDialog projectId={projectId} drafts={over.drafts} onClose={close} onDone={() => { left("dropped", over.drafts); }} />}
    </Stack>
  );
};
