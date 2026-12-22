import type { Decision } from "@contracts/plans";
import { DECISION_STATES } from "@contracts/plans";
import { DESTINATION_KINDS } from "@contracts/delegation";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text, Title } from "@mantine/core";
import { CatalogTable } from "@shared/table/CatalogTable";
import { lineCell, wordsCell } from "@shared/table/cells";
import { useAction } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { useWho } from "@shared/who";
import { readableMarkdown } from "@shared/ui/readable-markdown";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useNamedRecord } from "@shared/delegation/use-named-record";
import { decisionKey, isListed, itemName, itemWords, type ProjectDecision } from "@shared/decisions/answer";
import { DecisionCard, DecisionStateBadge, FullView, type OpensDecision, QuickAnswers } from "@shared/decisions/DecisionCard";
import { DecisionLabels } from "@shared/decisions/DecisionLabels";
import { DecisionReader } from "@shared/decisions/DecisionView";
import { useOpenedDecision } from "@shared/decisions/use-opened-decision";
import type { LabelsResponse } from "@contracts/drafts";
import { keysOf, matchesLabels, priorityRank, useLabelsOf } from "@shared/labels/use-labels";
import { IconPencil } from "@tabler/icons-react";
import { useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useAnsweredHere } from "./answered-here";
import { BulkAnswerBar } from "./BulkAnswer";
import { EVERY_DECISION_QUERY, NOTICES_QUERY, useDecisionsOf, useProjectDecisions } from "./queries";
import { DecisionFilterBar, type FilterOptions } from "./DecisionFilterBar";
import { Notices } from "./Notices";
import { OneByOne } from "./OneByOne";
import { Saved } from "./Saved";
import styles from "./decisions.module.css";
import { ALL_STATES, FILTER_PARAMS, type Group as Grouping, leavesSomeOut, useDecisionFilters } from "./filters";
import { enumOf } from "@shared/catalog/arguments";

const sorted = (values: Iterable<string>): string[] => [...new Set(values)].filter((value) => value !== "").sort((left, right) => left.localeCompare(right));

/** A record's own words in a cell: two lines of them, the rest on hover. */
const Words = ({ text }: Readonly<{ text: string }>) => (
  <Text size="sm" lineClamp={2} miw={130} title={text}>
    {text}
  </Text>
);

const titleCell = wordsCell((decision: ProjectDecision) => decision.title, 220);
const answerCell = wordsCell((decision: ProjectDecision) => decision.answer);
const shiftCell = (decision: ProjectDecision) => <Words text={decision.shift} />;
const itemCell = (decision: ProjectDecision) => <Words text={itemWords(decision)} />;

/** The items decisions came up in, each once, by the name a person knows it by. */
const itemsOf = (decisions: readonly ProjectDecision[]): FilterOptions["items"] =>
  [...new Map(decisions.filter((decision) => decision.item !== "").map((decision) => [decision.item, itemName(decision)]))].map(([value, label]) => ({ value, label })).sort((left, right) => left.label.localeCompare(right.label, undefined, { numeric: true }));
const stateCell = (decision: ProjectDecision) => <DecisionStateBadge decision={decision} />;
const labelsCell = (labelsOf: (projectId: string) => LabelsResponse) => (decision: ProjectDecision) => <DecisionLabels decision={decision} labels={labelsOf(decision.projectId)} />;
const actionsCell = (onOpen: OpensDecision, onFull: (decision: ProjectDecision) => void) => (decision: ProjectDecision) => (
  <Group gap={4} wrap="nowrap">
    <QuickAnswers decision={decision} onOpen={onOpen} oneLine />
    <FullView decision={decision} onFull={onFull} />
  </Group>
);

/** The decisions in the order they came, under the heading each belongs to; one unnamed group when the list is not grouped. */
const grouped = (decisions: readonly ProjectDecision[], by: Grouping, stateName: (decision: ProjectDecision) => string): readonly { readonly key: string; readonly title: string | null; readonly rows: readonly ProjectDecision[] }[] => {
  if (by === "none") return [{ key: "all", title: null, rows: decisions }];
  const titleOf = (decision: ProjectDecision): string => {
    if (by === "project") return decision.projectName;
    return by === "shift" ? decision.shift : stateName(decision);
  };
  const groups = new Map<string, ProjectDecision[]>();
  for (const decision of decisions) {
    const title = titleOf(decision);
    groups.set(title, [...(groups.get(title) ?? []), decision]);
  }
  return [...groups].sort(([left], [right]) => left.localeCompare(right)).map(([title, rows]) => ({ key: title, title, rows }));
};

/**
 * A project's decisions, or every project's: every state, with the open ones shown first, found by
 * state, project, shift, item, who answered, the days parked and answered, and words; sorted,
 * grouped, as cards or a table. Notices sit apart. An open decision is answered where it shows.
 */
export const DecisionsList = ({ tableId, projectId, showProject }: Readonly<{ tableId: string; projectId?: string; showProject: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const who = useWho();
  const { filters, set, clear } = useDecisionFilters();
  const found = useProjectDecisions(projectId, filters);
  const every = useDecisionsOf(projectId, EVERY_DECISION_QUERY);
  const noticed = useDecisionsOf(projectId, NOTICES_QUERY);
  // One dismissed, or filed with its shift, is read on the shift's own page.
  const notices = noticed.decisions.filter((notice) => notice.state === DECISION_STATES.open && !notice.archived);
  const { opened, openCard, openFull, onOpen } = useOpenedDecision();

  const labels = useLabelsOf(found.projects.map((project) => project.id));
  const shown = useMemo(() => {
    const wanted = { priorities: keysOf(filters.priorities), tags: keysOf(filters.tags) };
    const all = found.decisions.filter((decision) => (filters.project === "" || decision.projectId === filters.project) && matchesLabels(decision, wanted));
    if (filters.sort !== "priority") return all;
    // Each project ranks its own labels; the sort keeps the order they came in within a rank.
    const rank = (decision: ProjectDecision) => priorityRank(labels.of(decision.projectId).priorities, decision.priority);
    return all.toSorted((left, right) => (filters.order === "asc" ? rank(right) - rank(left) : rank(left) - rank(right)));
  }, [found.decisions, filters.project, filters.priorities, filters.tags, filters.sort, filters.order, labels]);
  useNamedRecord((kind, id, params) => {
    const decision = kind === DESTINATION_KINDS.decision ? every.decisions.find((candidate) => candidate.id === id) : undefined;
    if (decision === undefined) return false;
    // An answered decision is opened over the list that holds it.
    if (decision.state !== DECISION_STATES.open && filters.state === DECISION_STATES.open) params.set(FILTER_PARAMS.state, ALL_STATES);
    openCard(decision);
    return true;
  });
  const inProject = (decision: ProjectDecision): boolean => filters.project === "" || decision.projectId === filters.project;
  const options = useMemo<FilterOptions>(
    () => ({
      projects: found.projects.map((project) => ({ value: project.id, label: project.name })),
      shifts: sorted(every.decisions.filter(inProject).map((decision) => decision.shift)),
      items: itemsOf(every.decisions.filter((decision) => inProject(decision) && (filters.shift === "" || decision.shift === filters.shift))),
      people: sorted(every.decisions.map((decision) => decision.by)),
      labels: labels.all,
      records: every.decisions,
    }),
    [found.projects, every.decisions, filters.project, filters.shift, labels.all],
  );
  const answerable = shown.filter((decision) => decision.state === DECISION_STATES.open && !isListed(decision));
  const answered = useAnsweredHere(every.decisions);
  const lastAnswered = answered.at(-1);
  // One answered just now is read from its line above the list, though the list holds only open ones.
  const readable = lastAnswered === undefined || shown.some((decision) => decisionKey(decision) === decisionKey(lastAnswered)) ? shown : [...shown, lastAnswered];
  const ids = shown.map((decision) => decision.id);
  const decisionCard = useCallback(
    (decision: ProjectDecision) => <DecisionCard decision={decision} labels={labels.of(decision.projectId)} showProject={showProject} onFull={openFull} onOpen={openCard} />,
    [showProject, openFull, openCard, labels],
  );
  /** Whether a column of the table would hold anything. */
  const someHave = (field: "shift" | "answer"): boolean => shown.some((decision) => decision[field] !== "");
  const stateName = useCallback((decision: Decision) => t(`state.${decision.state}`), [t]);
  const groups = useMemo(() => grouped(shown, filters.group, stateName), [shown, filters.group, stateName]);

  useAction(
    () => ({
      descriptor: {
        key: "decision.open",
        kind: ACTION_KINDS.navigate,
        description: "Open a decision that is listed, to read it and, when it is open, answer it.",
        arguments: {
          type: "object",
          properties: { decisionId: { type: "string", enum: enumOf(ids), description: "The decision." } },
          required: ["decisionId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: (args) => {
        const decision = shown.find((candidate) => candidate.id === args.decisionId) ?? null;
        if (decision === null) onOpen(null);
        else openCard(decision);
        // The agent gets what the person now sees: the question, its default and how to undo it.
        return decision === null ? null : { title: decision.title, state: decision.state, project: decision.projectName, shift: decision.shift, item: itemName(decision), text: readableMarkdown(decision.text), answer: decision.answer };
      },
    }),
    [ids.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "decision.find",
        kind: ACTION_KINDS.navigate,
        description: "Choose which decisions the list shows: their state, the words to find, a shift, an item, who answered, the order and the grouping. A field left out keeps its choice.",
        arguments: {
          type: "object",
          properties: {
            state: { type: "string", description: "open, all, answered, approved, rejected, follow-up, later (put off into a draft) or ignored." },
            words: { type: "string", description: "Words to find in the title, the text and the answer." },
            shift: { type: "string", description: "A shift's name." },
            item: { type: "string", description: "An item's id." },
            by: { type: "string", description: "Who answered." },
            sort: { type: "string", description: "parked, answered, shift, title, state or priority." },
            priorities: { type: "string", description: "Priorities by key, between commas; - for none set." },
            tags: { type: "string", description: "Tags by key, between commas; - for none." },
            order: { type: "string", description: "asc or desc." },
            group: { type: "string", description: "none, project, shift or state." },
          },
          required: [],
          additionalProperties: false,
        },
      },
      run: (args) => {
        set(Object.fromEntries(Object.entries(args).filter(([, value]) => typeof value === "string")));
        return null;
      },
    }),
    [set],
  );

  return (
    <Stack gap="md">
      <DecisionFilterBar filters={filters} onChange={set} onClear={clear} options={options} showProject={showProject} />
      <BulkAnswerBar projectId={projectId ?? ""} decisions={answerable} />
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
      <QueryState isPending={found.isPending} error={found.error} hasData={found.hasData} onRetry={found.refetch}>
      {shown.length === 0 ? (
        <StateView state={{ kind: "empty", message: filters.state === DECISION_STATES.open && !leavesSomeOut(filters) ? t("empty") : t("emptyFound") }} />
      ) : (
        groups.map((group) => (
          <Stack key={group.key} gap="xs" className={styles.cards} data-testid="decision-group" data-group={group.title ?? ""}>
            {group.title !== null && (
              <Title order={3} size="h5">
                {group.title === "" ? t("group.unnamed") : group.title} <Text span c="dimmed" size="sm">{group.rows.length}</Text>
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
              columns={[
                {
                  key: "title",
                  header: t("columns.title"),
                  accessor: titleCell,
                },
                { key: "state", header: t("columns.status"), accessor: stateCell },
                { key: "labels", header: t("columns.labels"), accessor: labelsCell(labels.of) },
                ...(showProject ? [{ key: "projectName", header: t("columns.project") }] : []),
                ...(someHave("shift") ? [{ key: "shift", header: t("columns.shift"), accessor: shiftCell }] : []),
                ...(shown.some((decision) => itemWords(decision) !== "") ? [{ key: "item", header: t("columns.item"), accessor: itemCell }] : []),
                { key: "created", header: t("columns.created"), accessor: lineCell((decision: ProjectDecision) => (decision.created === "" ? "" : format.dateTime(decision.created))) },
                // Open decisions have no answer, so its columns come only with a list that holds answered ones.
                ...(filters.state === DECISION_STATES.open
                  ? []
                  : [
                      ...(someHave("answer") ? [{ key: "answer", header: t("card.answer"), accessor: answerCell }] : []),
                      { key: "by", header: t("card.by"), accessor: who },
                      { key: "answeredAt", header: t("card.answered"), accessor: lineCell((decision: ProjectDecision) => (decision.answeredAt === "" ? "" : format.dateTime(decision.answeredAt))) },
                    ]),
                {
                  key: "actions",
                  header: tCommon("columns.actions"),
                  accessor: actionsCell(openCard, openFull),
                },
              ]}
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
