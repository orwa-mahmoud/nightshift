import { DESTINATION_KINDS } from "@contracts/delegation";
import { type Decision, DECISION_STATES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text, Title } from "@mantine/core";
import { DecisionCard } from "@shared/decisions/DecisionCard";
import { DecisionReader } from "@shared/decisions/DecisionView";
import { decisionKey, isListed, type ProjectDecision } from "@shared/decisions/answer";
import { useOpenedDecision } from "@shared/decisions/use-opened-decision";
import { NamedRecordGone } from "@shared/delegation/NamedRecordGone";
import { NAMED, useNamedRecord } from "@shared/delegation/use-named-record";
import { useFormat } from "@shared/format";
import { keysOf, matchesLabels, useLabelsOf } from "@shared/labels/use-labels";
import { projectChoices, useProjectNames } from "@shared/project-names";
import { CatalogTable } from "@shared/table/CatalogTable";
import { sortedBy } from "@shared/table/row-order";
import type { PageOrder } from "@shared/table/use-table-address";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useWho } from "@shared/who";
import { IconPencil } from "@tabler/icons-react";
import { useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { BulkAnswerActions } from "./BulkAnswer";
import { DecisionFilterBar, type FilterOptions } from "./DecisionFilterBar";
import { Notices } from "./Notices";
import { OneByOne } from "./OneByOne";
import { Saved } from "./Saved";
import { useAnsweredHere } from "./answered-here";
import { useDecisionColumns } from "./decision-columns";
import styles from "./decisions.module.css";
import { SORT_COLUMNS, sortValuesOf } from "./decision-order";
import { byName, itemsOf, named } from "./filter-options";
import { ALL_STATES, FILTER_PARAMS, type Group as Grouping, leavesSomeOut, type Order, type Sort, SORTS, useDecisionFilters } from "./filters";
import { EVERY_DECISION_QUERY, NOTICES_QUERY, useDecisionsOf, useProjectDecisions } from "./queries";
import { useListActions } from "./use-list-actions";

/** Decisions under one heading; the title is null when the list is not grouped, and empty for the decisions that have none. */
interface DecisionGroup {
  readonly key: string;
  readonly title: string | null;
  readonly rows: readonly ProjectDecision[];
}

/** The decisions in the order they came, under the heading each belongs to. Shifts of one name in two projects are two, each named with its project. */
const grouped = (decisions: readonly ProjectDecision[], by: Grouping, stateName: (decision: ProjectDecision) => string): readonly DecisionGroup[] => {
  if (by === "none") return [{ key: "all", title: null, rows: decisions }];
  const projectOf = new Map(decisions.map((decision) => [decision.shift, decision.projectId]));
  const shared = new Set(decisions.filter((decision) => decision.shift !== "" && projectOf.get(decision.shift) !== decision.projectId).map((decision) => decision.shift));
  const titleOf = (decision: ProjectDecision): string => {
    if (by === "project") return decision.projectName;
    if (by === "state") return stateName(decision);
    return shared.has(decision.shift) ? `${decision.shift} · ${decision.projectName}` : decision.shift;
  };
  const groups = new Map<string, ProjectDecision[]>();
  for (const decision of decisions) {
    const title = titleOf(decision);
    groups.set(title, [...(groups.get(title) ?? []), decision]);
  }
  return [...groups].sort(([left], [right]) => byName(left, right)).map(([title, rows]) => ({ key: title, title, rows }));
};

/**
 * A project's decisions, or every project's: every state, with the open ones shown first, found by
 * state, project, shift, item, who answered, the days parked and answered, and words; sorted,
 * grouped, as cards or a table. Notices sit apart. An open decision is answered where it shows.
 */
export const DecisionsList = ({ tableId, projectId, showProject }: Readonly<{ tableId: string; projectId?: string; showProject: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const format = useFormat();
  const { filters, set, clear } = useDecisionFilters();
  const found = useProjectDecisions(projectId, filters);
  const projectNames = useProjectNames();
  const every = useDecisionsOf(projectId, EVERY_DECISION_QUERY);
  const noticed = useDecisionsOf(projectId, NOTICES_QUERY);
  // One dismissed, or filed with its shift, is read on the shift's own page.
  const notices = noticed.decisions.filter((notice) => notice.state === DECISION_STATES.open && !notice.archived);
  const { opened, openCard, openFull, onOpen } = useOpenedDecision();

  const labels = useLabelsOf(found.projects.map((project) => project.id));
  const who = useWho();
  const sortValues = useMemo(() => sortValuesOf(labels.of, who), [labels.of, who]);
  const shown = useMemo(() => {
    const wanted = { priorities: keysOf(filters.priorities), tags: keysOf(filters.tags) };
    const all = found.decisions.filter((decision) => (filters.project === "" || decision.projectId === filters.project) && matchesLabels(decision, wanted));
    return sortedBy(all, sortValues[filters.sort], filters.order);
  }, [found.decisions, filters.project, filters.priorities, filters.tags, filters.sort, filters.order, sortValues]);
  const sortBy = useCallback((sort: Sort, order: Order) => { set(sort === filters.sort ? { order } : { sort }); }, [set, filters.sort]);
  const order = useMemo<PageOrder>(
    () => ({
      column: SORT_COLUMNS[filters.sort],
      direction: filters.order,
      onChange: (column, direction) => {
        const sort = SORTS.find((one) => SORT_COLUMNS[one] === column);
        if (sort !== undefined) sortBy(sort, direction);
      },
    }),
    [filters.sort, filters.order, sortBy],
  );
  const letGo = useNamedRecord((kind, id, params) => {
    if (kind !== DESTINATION_KINDS.decision) return NAMED.unread;
    const decision = every.decisions.find((candidate) => candidate.id === id);
    if (decision === undefined) return every.isRead && noticed.isRead && !noticed.decisions.some((notice) => notice.id === id) ? NAMED.gone : NAMED.unread;
    // An answered decision is opened over the list that holds it.
    if (decision.state !== DECISION_STATES.open && filters.state === DECISION_STATES.open) params.set(FILTER_PARAMS.state, ALL_STATES);
    openCard(decision);
    return NAMED.opened;
  });
  const inProject = (decision: ProjectDecision): boolean => filters.project === "" || decision.projectId === filters.project;
  const options = useMemo<FilterOptions>(
    () => ({
      projects: projectChoices(found.projects, projectNames),
      shifts: named(every.decisions.filter(inProject).map((decision) => decision.shift)),
      items: itemsOf(every.decisions.filter((decision) => inProject(decision) && (filters.shift === "" || decision.shift === filters.shift))),
      people: named(every.decisions.map((decision) => decision.by)),
      labels: labels.all,
      records: every.decisions,
      isRead: every.isRead,
    }),
    [found.projects, projectNames, every.decisions, every.isRead, filters.project, filters.shift, labels.all],
  );
  const answerable = shown.filter((decision) => decision.state === DECISION_STATES.open && !isListed(decision));
  const answered = useAnsweredHere(every.decisions);
  const lastAnswered = answered.at(-1);
  // One answered just now is read from its line above the list, though the list holds only open ones.
  const readable = lastAnswered === undefined || shown.some((decision) => decisionKey(decision) === decisionKey(lastAnswered)) ? shown : [...shown, lastAnswered];
  const decisionCard = useCallback(
    (decision: ProjectDecision) => <DecisionCard decision={decision} labels={labels.of(decision.projectId)} showProject={showProject} onFull={openFull} onOpen={openCard} />,
    [showProject, openFull, openCard, labels],
  );
  const columns = useDecisionColumns({ shown, state: filters.state, sortValues, labelsOf: labels.of, showProject, onOpen: openCard, onFull: openFull });
  const stateName = useCallback((decision: Decision) => t(`state.${decision.state}`), [t]);
  const groups = useMemo(() => grouped(shown, filters.group, stateName), [shown, filters.group, stateName]);

  useListActions({ projectId, shown, openCard, close: () => { onOpen(null); }, set });

  return (
    <Stack gap="md">
      <NamedRecordGone letGo={letGo} />
      <DecisionFilterBar filters={filters} onChange={set} onSort={sortBy} onClear={clear} options={options} showProject={showProject} />
      <BulkAnswerActions projectId={projectId ?? ""} decisions={answerable} />
      {filters.state === DECISION_STATES.open && lastAnswered !== undefined && (
        <div aria-live="polite">
          <Saved key={decisionKey(lastAnswered)} decision={lastAnswered}>
            <Group gap="xs">
              <Button size="compact-sm" variant="default" leftSection={<IconPencil size={14} />} onClick={() => { openCard(lastAnswered); }}>
                {t("change.label")}
              </Button>
              {answered.length > 1 && (
                <Button size="compact-sm" variant="subtle" onClick={() => { set({ state: ALL_STATES, sort: "answered" }); }}>
                  {t("answeredHere.all", { number: answered.length })}
                </Button>
              )}
            </Group>
          </Saved>
        </div>
      )}
      {found.unread.length > 0 && <StateView state={{ kind: "failed", message: t("unread", { names: format.list(found.unread) }), onRetry: found.refetch }} />}
      <QueryState isPending={found.isPending} error={found.error} hasData={found.hasData} onRetry={found.refetch}>
      {shown.length === 0 ? (
        <StateView state={(filters.state === DECISION_STATES.open || filters.state === ALL_STATES) && !leavesSomeOut(filters) ? { kind: "empty", message: t("empty") } : { kind: "empty", message: t("emptyFound"), action: { label: t("filters.clearAll"), onClick: clear } }} />
      ) : (
        groups.map((group) => (
          <Stack key={group.key} gap="xs" className={styles.cards} data-testid="decision-group" data-group={group.title ?? ""}>
            {group.title !== null && (
              <Title order={3} size="h5">
                {group.title === "" ? t("group.unnamed") : <bdi>{group.title}</bdi>} <Text span c="dimmed" size="sm">{group.rows.length}</Text>
              </Title>
            )}
            <CatalogTable<ProjectDecision>
              tableId={group.title === null ? tableId : `${tableId}-${group.key}`}
              label={group.title ?? t("table")}
              rows={group.rows}
              rowKey={decisionKey}
              onRowClick={(decision) => { openCard(decision); }}
              toolsIn="none"
              layout={filters.view}
              order={order}
              columns={columns}
              card={decisionCard}
            />
          </Stack>
        ))
      )}
      </QueryState>
      {notices.length > 0 && <Notices notices={notices} showProject={showProject} />}
      <DecisionReader decisions={readable} {...opened} onOpen={onOpen} />
      <OneByOne projectId={projectId ?? ""} found={every} />
    </Stack>
  );
};
