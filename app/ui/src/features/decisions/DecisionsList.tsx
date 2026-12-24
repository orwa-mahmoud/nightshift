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
import { NamedRecordGone } from "@shared/delegation/NamedRecordGone";
import { NAMED, useNamedRecord } from "@shared/delegation/use-named-record";
import { projectChoices, useProjectNames } from "@shared/project-names";
import { decisionKey, isListed, itemName, itemWords, type ProjectDecision } from "@shared/decisions/answer";
import { DecisionCard, DecisionStateBadge, FullView, type OpensDecision, QuickAnswers } from "@shared/decisions/DecisionCard";
import { DecisionLabels } from "@shared/decisions/DecisionLabels";
import { DecisionReader } from "@shared/decisions/DecisionView";
import { useOpenedDecision } from "@shared/decisions/use-opened-decision";
import type { Label, LabelsResponse } from "@contracts/drafts";
import { allLabels, keysOf, keysText, labelKeyOf, labelsQuery, matchesLabels, NOT_SET, priorityRank, useLabelsOf } from "@shared/labels/use-labels";
import { IconPencil } from "@tabler/icons-react";
import type { Choice } from "@shared/ui/choices";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useAnsweredHere } from "./answered-here";
import { BulkAnswerActions } from "./BulkAnswer";
import { EVERY_DECISION_QUERY, NOTICES_QUERY, readDecisions, useDecisionsOf, useProjectDecisions } from "./queries";
import { DecisionFilterBar, type FilterOptions } from "./DecisionFilterBar";
import { Notices } from "./Notices";
import { OneByOne } from "./OneByOne";
import { Saved } from "./Saved";
import styles from "./decisions.module.css";
import { ALL_STATES, type DecisionFilters, FILTER_PARAMS, type Group as Grouping, GROUPS, leavesSomeOut, ORDERS, SORTS, STATE_CHOICES, useDecisionFilters } from "./filters";
import { enumOf, noneNamed, titled } from "@shared/catalog/arguments";

/** By name, with a number in it read as one: a day's second shift comes before its tenth. */
const byName = (left: string, right: string): number => left.localeCompare(right, undefined, { numeric: true });

const sorted = (values: Iterable<string>): string[] => [...new Set(values)].filter((value) => value !== "").sort(byName);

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
  [...new Map(decisions.filter((decision) => decision.item !== "").map((decision) => [decision.item, itemName(decision)]))].map(([value, label]) => ({ value, label })).sort((left, right) => byName(left.label, right.label));

/** Names a filter can be set to, each its own label. */
const named = (values: Iterable<string>): Choice[] => sorted(values).map((value) => ({ value, label: value }));

/** What a call sets a filter to: a choice by its value or its name, or nothing to let go of it; any other is refused with the ones there are. */
const choiceMeant = (choices: readonly Choice[], said: string, what: string): string => {
  const sought = said.trim().toLowerCase();
  if (sought === "") return "";
  const found = choices.find((choice) => choice.value === said) ?? choices.find((choice) => choice.label.toLowerCase() === sought);
  if (found !== undefined) return found.value;
  throw noneNamed(what, said, choices.map((choice) => titled(choice.value, choice.label)));
};

/** The keys of the labels a call names between commas; the mark for "not set" stands for the decisions that carry none. */
const labelsMeant = (labels: readonly Label[], said: string, what: string, carried: readonly (string | null)[]): string =>
  keysText(keysOf(said).map((word) => (word.trim() === NOT_SET ? NOT_SET : labelKeyOf(labels, word.trim(), what, carried))));

/** The filters a call sets, each to one there is: a name no decision holds is refused, never shown as an empty list. */
const filtersMeant = (said: Partial<DecisionFilters>, decisions: readonly ProjectDecision[], labels: LabelsResponse): Partial<DecisionFilters> => ({
  ...said,
  ...(said.shift === undefined ? {} : { shift: choiceMeant(named(decisions.map((decision) => decision.shift)), said.shift, "shift") }),
  ...(said.item === undefined ? {} : { item: choiceMeant(itemsOf(decisions), said.item, "item") }),
  ...(said.by === undefined ? {} : { by: choiceMeant(named(decisions.map((decision) => decision.by)), said.by, "person who answered") }),
  ...(said.priorities === undefined ? {} : { priorities: labelsMeant(labels.priorities, said.priorities, "priority", decisions.map((decision) => decision.priority)) }),
  ...(said.tags === undefined ? {} : { tags: labelsMeant(labels.tags, said.tags, "tag", decisions.flatMap((decision) => decision.tags)) }),
});

const stateCell = (decision: ProjectDecision) => <DecisionStateBadge decision={decision} />;
const labelsCell = (labelsOf: (projectId: string) => LabelsResponse) => (decision: ProjectDecision) => <DecisionLabels decision={decision} labels={labelsOf(decision.projectId)} />;
const actionsCell = (onOpen: OpensDecision, onFull: (decision: ProjectDecision) => void) => (decision: ProjectDecision) => (
  <Group gap={4} wrap="nowrap">
    <QuickAnswers decision={decision} onOpen={onOpen} oneLine />
    <FullView decision={decision} onFull={onFull} />
  </Group>
);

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
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const who = useWho();
  const client = useQueryClient();
  const { filters, set, clear } = useDecisionFilters();
  const found = useProjectDecisions(projectId, filters);
  const projectNames = useProjectNames();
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
    }),
    [found.projects, projectNames, every.decisions, filters.project, filters.shift, labels.all],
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
    [shown.map((decision) => `${decision.id} ${decision.state} ${decision.answer}`).join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "decision.find",
        kind: ACTION_KINDS.navigate,
        description: "Choose which decisions the list shows: their state, the words to find, a shift, an item, who answered, the order and the grouping. A field left out keeps its choice, and an empty one lets go of it.",
        arguments: {
          type: "object",
          properties: {
            state: { type: "string", enum: [...STATE_CHOICES], description: "Which ones by how they stand; later is put off into a draft." },
            words: { type: "string", description: "Words to find in the title, the text and the answer." },
            shift: { type: "string", description: "A shift's name, one that decisions came up in." },
            item: { type: "string", description: "An item, by its id or its title." },
            by: { type: "string", description: "Who answered, by name." },
            sort: { type: "string", enum: [...SORTS], description: "What the list is sorted by." },
            priorities: { type: "string", description: "Priorities by name, between commas; - for none set." },
            tags: { type: "string", description: "Tags by name, between commas; - for none." },
            order: { type: "string", enum: [...ORDERS], description: "Earliest first, or latest first." },
            group: { type: "string", enum: [...GROUPS], description: "What the list is grouped by; none is one list." },
          },
          required: [],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const said = Object.fromEntries(Object.entries(args).filter(([, value]) => typeof value === "string")) as Partial<DecisionFilters>;
        const decisions = await readDecisions(client, projectId ?? "");
        const carried = await Promise.all([...new Set(decisions.map((decision) => decision.projectId))].map((id) => client.query(labelsQuery(id))));
        set(filtersMeant(said, decisions, allLabels(carried)));
        return null;
      },
    }),
    [set, client, projectId],
  );

  return (
    <Stack gap="md">
      <NamedRecordGone letGo={letGo} />
      <DecisionFilterBar filters={filters} onChange={set} onClear={clear} options={options} showProject={showProject} />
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
        <StateView state={filters.state === DECISION_STATES.open && !leavesSomeOut(filters) ? { kind: "empty", message: t("empty") } : { kind: "empty", message: t("emptyFound"), action: { label: t("filters.clearAll"), onClick: clear } }} />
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
