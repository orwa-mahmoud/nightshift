import type { Decision, DecisionsResponse } from "@contracts/plans";
import { DECISION_QUERY, DECISION_STATES, PLAN_PATHS } from "@contracts/plans";
import { DESTINATION_KINDS } from "@contracts/delegation";
import { PROJECT_STATES } from "@contracts/projects";
import type { Receipt } from "@contracts/catalog";
import { ACTION_KINDS, RECEIPT_STATUSES } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { ActionIcon, Badge, Button, Group, Menu, Stack, Text, Title, Tooltip } from "@mantine/core";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardTitle } from "@shared/table/CardTitle";
import { IconArrowsMaximize, IconCheck, IconClockPause, IconDots, IconEyeOff, IconGavel, IconListCheck, IconX } from "@tabler/icons-react";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { reportError } from "@shared/api/report-error";
import { clickCall, useAction, useCatalog } from "@shared/catalog/context";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";
import { useFormat } from "@shared/format";
import { readableMarkdown } from "@shared/ui/readable-markdown";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useNamedRecord } from "@shared/delegation/use-named-record";
import { useProjects } from "@shared/projects/use-projects";
import { ANSWER_COLOURS, type Answer, decisionKey, type ProjectDecision, STATE_COLOURS, useDecisionAnswer } from "@shared/decisions/answer";
import { DecisionLabels, useDecisionLabel } from "@shared/decisions/DecisionLabels";
import { DecisionReader, decisionTitle } from "@shared/decisions/DecisionView";
import type { LabelsResponse } from "@contracts/drafts";
import { keysOf, matchesLabels, priorityRank, useLabelsOf } from "@shared/labels/use-labels";
import { Inlines } from "@shared/markdown/Blocks";
import { parseInline } from "@shared/markdown/parse";
import { READER_SURFACES } from "@shared/records/RecordReader";
import { useMutation, useQueries } from "@tanstack/react-query";
import { useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { BulkAnswerBar } from "./BulkAnswer";
import { DecisionFilterBar, type FilterOptions } from "./DecisionFilterBar";
import { Notices } from "./Notices";
import styles from "./decisions.module.css";
import { ALL_STATES, type DecisionFilters, decisionQuery, FILTER_PARAMS, type Group as Grouping, useDecisionFilters } from "./filters";
import { enumOf } from "@shared/catalog/arguments";

/** The answers a card sends in one click; a rejection asks why and a follow-up names a plan, so both open the decision. */
type QuickAnswer = Extract<Answer, "approve" | "later" | "ignore">;

const NOTICES_QUERY = new URLSearchParams({ [DECISION_QUERY.kind]: "notice" }).toString();
const EVERY_DECISION_QUERY = new URLSearchParams({ [DECISION_QUERY.kind]: "decision" }).toString();

/** One request per project for `query`, each answer's decisions given the project they belong to. */
const useDecisionsOf = (projectId: string | undefined, query: string) => {
  const list = useProjects();
  const projects = list.data?.projects.filter((project) => (projectId === undefined ? project.state === PROJECT_STATES.ready : project.id === projectId)) ?? [];
  const results = useQueries({
    queries: projects.map((project) => ({
      queryKey: [...QUERY_KEYS.decisions(project.id), query] as const,
      queryFn: ({ signal }) => getJson<DecisionsResponse>(`${fillPath(PLAN_PATHS.decisions, { projectId: project.id })}?${query}`, signal),
    })),
  });
  const decisions: ProjectDecision[] = results.flatMap((result, index) => {
    const project = projects[index];
    if (project === undefined || result.data === undefined) return [];
    return result.data.decisions.map((decision) => ({ ...decision, projectId: project.id, projectName: project.name }));
  });
  return {
    decisions,
    projects,
    isPending: list.isPending || results.some((result) => result.isPending),
    error: list.error ?? results.find((result) => result.error !== null)?.error ?? null,
    hasData: list.data !== undefined && (results.length === 0 || results.some((result) => result.data !== undefined)),
    refetch: () => {
      if (list.error !== null) void list.refetch();
      for (const result of results) {
        if (result.error !== null) void result.refetch();
      }
    },
  };
};

const OPEN_QUERY = new URLSearchParams({ [DECISION_QUERY.kind]: "decision", [DECISION_QUERY.state]: DECISION_STATES.open }).toString();

/** How many decisions wait for an answer across every ready project. */
export const useWaitingDecisions = (): number => useDecisionsOf(undefined, OPEN_QUERY).decisions.length;

/** The requested project's decisions that the filters ask for, or every ready project's. */
export const useProjectDecisions = (projectId: string | undefined, filters: DecisionFilters) => useDecisionsOf(projectId, decisionQuery(filters));

const sorted = (values: Iterable<string>): string[] => [...new Set(values)].filter((value) => value !== "").sort((left, right) => left.localeCompare(right));

/** What went wrong with a one-click answer: it failed to go, or the catalog refused it; null while nothing did. */
const answeringProblem = (error: Error | null, receipt: Receipt | undefined, problemOf: (receipt: Receipt) => string, failed: string): string | null => {
  if (error !== null) return failed;
  return receipt !== undefined && receipt.status !== RECEIPT_STATUSES.executed ? problemOf(receipt) : null;
};

type Opens = (decision: ProjectDecision, answer: Answer) => void;

/** The answers an open decision takes where it is listed, on its card and in its row alike; nothing for an answered one. */
const DecisionActions = ({ decision, onOpen }: Readonly<{ decision: ProjectDecision; onOpen: Opens }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const answering = useMutation({
    mutationFn: (answer: QuickAnswer) => catalog.execute(clickCall("decision.answer", { projectId: decision.projectId, decisionId: decision.id, answer, note: "", plan: "" })),
    onError: (error) => { reportError(error, "decision.answer"); },
  });
  const problem = answeringProblem(answering.error, answering.data, problemOf, tCommon("errors.internal"));
  if (decision.state !== DECISION_STATES.open) return null;
  return (
    <Stack gap={4}>
      <Group gap={6} wrap="nowrap" onClick={(event) => { event.stopPropagation(); }}>
        <Button
          size="xs"
          px="xs"
          color={ANSWER_COLOURS.approve}
          leftSection={<IconCheck size={14} />}
          loading={answering.isPending && answering.variables === "approve"}
          disabled={answering.isPending}
          onClick={() => { answering.mutate("approve"); }}
        >
          {t("quick.approve")}
        </Button>
        <Tooltip label={t("quick.rejectHint")} openDelay={300}>
          <Button size="xs" px="xs" variant="light" color={ANSWER_COLOURS.reject} leftSection={<IconX size={14} />} disabled={answering.isPending} onClick={() => { onOpen(decision, "reject"); }}>
            {t("quick.reject")}
          </Button>
        </Tooltip>
        <Tooltip label={t("answer.hints.later")} openDelay={300}>
          <Button
            size="xs"
            px="xs"
            variant="light"
            color={ANSWER_COLOURS.later}
            leftSection={<IconClockPause size={14} />}
            loading={answering.isPending && answering.variables === "later"}
            disabled={answering.isPending}
            onClick={() => { answering.mutate("later"); }}
          >
            {t("quick.later")}
          </Button>
        </Tooltip>
        <Menu position="bottom-start" width={260} withinPortal>
          <Menu.Target>
            <Tooltip label={t("quick.more")} openDelay={300}>
              <ActionIcon variant="default" size={30} radius="md" aria-label={t("quick.more")} disabled={answering.isPending}>
                <IconDots size={16} />
              </ActionIcon>
            </Tooltip>
          </Menu.Target>
          <Menu.Dropdown>
            <Menu.Item leftSection={<IconListCheck size={16} />} onClick={() => { onOpen(decision, "follow-up"); }}>
              <Text size="sm" fw={500}>{t("answer.follow-up")}</Text>
              <Text size="xs" c="dimmed">{t("answer.hints.follow-up")}</Text>
            </Menu.Item>
            <Menu.Item leftSection={<IconEyeOff size={16} />} onClick={() => { answering.mutate("ignore"); }}>
              <Text size="sm" fw={500}>{t("answer.ignore")}</Text>
              <Text size="xs" c="dimmed">{t("answer.hints.ignore")}</Text>
            </Menu.Item>
          </Menu.Dropdown>
        </Menu>
      </Group>
      {problem !== null && <Text size="xs" c="red" role="alert">{problem}</Text>}
    </Stack>
  );
};

/** A record's own words in a cell: two lines of them, the rest on hover. */
const Words = ({ text }: Readonly<{ text: string }>) => (
  <Text size="sm" lineClamp={2} miw={130} title={text}>
    {text}
  </Text>
);

/** Opens a decision filling the screen. */
const FullView = ({ decision, onFull }: Readonly<{ decision: ProjectDecision; onFull: (decision: ProjectDecision) => void }>) => {
  const { t } = useTranslation();
  return (
    <Tooltip label={t("record.full")}>
      <ActionIcon variant="subtle" size="sm" aria-label={`${t("record.full")}: ${decisionTitle(decision)}`} onClick={(event) => { event.stopPropagation(); onFull(decision); }}>
        <IconArrowsMaximize size={14} />
      </ActionIcon>
    </Tooltip>
  );
};

const DecisionState = ({ decision }: Readonly<{ decision: ProjectDecision }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  return (
    <Badge color={STATE_COLOURS[decision.state]} data-testid="decision-state">
      {t(`state.${decision.state}`)}
    </Badge>
  );
};

/** One decision's card: its state, where it came from, when it was parked and answered, and for an open one the answers a click gives. */
const DecisionCard = ({
  decision,
  labels,
  showProject,
  onFull,
  onOpen,
}: Readonly<{ decision: ProjectDecision; labels: LabelsResponse; showProject: boolean; onFull: (decision: ProjectDecision) => void; onOpen: Opens }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const format = useFormat();
  const open = decision.state === DECISION_STATES.open;
  return (
    <Stack gap="xs" data-testid="decision-card" data-state={decision.state}>
      <Group gap={8} wrap="nowrap" align="flex-start" justify="space-between">
        <Group gap={8} wrap="nowrap" align="flex-start" style={{ flex: 1, minWidth: 0 }}>
          <IconGavel size={18} color="var(--mantine-primary-color-filled)" style={{ flex: "none", marginTop: 2 }} />
          {/* A long question shows its first lines; the whole of it is one press away, in the decision. */}
          <CardTitle fw={600} lineClamp={4}>
            <Inlines inline={parseInline(decision.title)} />
          </CardTitle>
        </Group>
        <Group gap={2} wrap="nowrap" style={{ flex: "none" }}>
          <DecisionState decision={decision} />
          <FullView decision={decision} onFull={onFull} />
        </Group>
      </Group>
      <DecisionLabels decision={decision} labels={labels} />
      <Text size="xs" c="dimmed" lineClamp={2}>
        {[showProject ? decision.projectName : null, decision.run === "" ? null : decision.run, decision.item === "" ? null : decision.item].filter((part) => part !== null).join(" · ")}
      </Text>
      <Text size="xs" c="dimmed">
        {t("card.parkedOn", { when: format.dateTime(decision.created) })}
        {!open && ` · ${decision.answeredAt === "" ? t("card.answeredUnknown") : t("card.answeredOn", { when: format.dateTime(decision.answeredAt) })}`}
        {!open && decision.by !== "" && ` · ${t("card.answeredBy", { who: decision.by })}`}
      </Text>
      {decision.answer !== "" && (
        <Text size="sm" lineClamp={2} data-testid="decision-answer-text">
          {decision.answer}
        </Text>
      )}
      <DecisionActions decision={decision} onOpen={onOpen} />
    </Stack>
  );
};

/** The decisions in the order they came, under the heading each belongs to; one unnamed group when the list is not grouped. */
const grouped = (decisions: readonly ProjectDecision[], by: Grouping, stateName: (decision: ProjectDecision) => string): readonly { readonly key: string; readonly title: string | null; readonly rows: readonly ProjectDecision[] }[] => {
  if (by === "none") return [{ key: "all", title: null, rows: decisions }];
  const titleOf = (decision: ProjectDecision): string => {
    if (by === "project") return decision.projectName;
    return by === "run" ? decision.run : stateName(decision);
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
 * state, project, run, item, who answered, the days parked and answered, and words; sorted,
 * grouped, as cards or a table. Notices sit apart. An open decision is answered where it shows.
 */
export const DecisionsList = ({ tableId, projectId, showProject }: Readonly<{ tableId: string; projectId?: string; showProject: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const { filters, set, clear } = useDecisionFilters();
  const found = useProjectDecisions(projectId, filters);
  const every = useDecisionsOf(projectId, EVERY_DECISION_QUERY);
  const noticed = useDecisionsOf(projectId, NOTICES_QUERY);
  const [opened, setOpened] = useState<{ readonly key: string; readonly full: boolean; readonly answer?: Answer | undefined } | null>(null);
  const openKey = useCallback((key: string | null) => { setOpened((was) => (key === null ? null : { key, full: was?.full ?? false })); }, []);
  const openFull = useCallback((decision: ProjectDecision) => { setOpened({ key: decisionKey(decision), full: true }); }, []);
  const openCard = useCallback((decision: ProjectDecision, answer?: Answer) => { setOpened({ key: decisionKey(decision), full: false, answer }); }, []);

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
      runs: sorted(every.decisions.filter(inProject).map((decision) => decision.run)),
      items: sorted(every.decisions.filter((decision) => inProject(decision) && (filters.run === "" || decision.run === filters.run)).map((decision) => decision.item)),
      people: sorted(every.decisions.map((decision) => decision.by)),
      labels: labels.all,
      records: every.decisions,
    }),
    [found.projects, every.decisions, filters.project, filters.run, labels.all],
  );
  const open = shown.filter((decision) => decision.state === DECISION_STATES.open);
  const ids = shown.map((decision) => decision.id);
  const decisionCard = useCallback(
    (decision: ProjectDecision) => <DecisionCard decision={decision} labels={labels.of(decision.projectId)} showProject={showProject} onFull={openFull} onOpen={openCard} />,
    [showProject, openFull, openCard, labels],
  );
  const stateName = useCallback((decision: Decision) => t(`state.${decision.state}`), [t]);
  const groups = useMemo(() => grouped(shown, filters.group, stateName), [shown, filters.group, stateName]);

  useDecisionAnswer(open);
  useDecisionLabel(shown, labels.all);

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
        setOpened(decision === null ? null : { key: decisionKey(decision), full: false });
        // The agent gets what the person now sees: the question, its default and how to undo it.
        return decision === null ? null : { title: decision.title, state: decision.state, project: decision.projectName, run: decision.run, item: decision.item, text: readableMarkdown(decision.text), answer: decision.answer };
      },
    }),
    [ids.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "decision.find",
        kind: ACTION_KINDS.navigate,
        description: "Choose which decisions the list shows: their state, the words to find, a run, an item, who answered, the order and the grouping. A field left out keeps its choice.",
        arguments: {
          type: "object",
          properties: {
            state: { type: "string", description: "open, all, answered, approved, rejected, follow-up, later (put off into a draft) or ignored." },
            words: { type: "string", description: "Words to find in the title, the text and the answer." },
            run: { type: "string", description: "A run's name." },
            item: { type: "string", description: "An item's id." },
            by: { type: "string", description: "Who answered." },
            sort: { type: "string", description: "parked, answered, run, title, state or priority." },
            priorities: { type: "string", description: "Priorities by key, between commas; - for none set." },
            tags: { type: "string", description: "Tags by key, between commas; - for none." },
            order: { type: "string", description: "asc or desc." },
            group: { type: "string", description: "none, project, run or state." },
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
      <BulkAnswerBar decisions={open} />
      <QueryState isPending={found.isPending} error={found.error} hasData={found.hasData} onRetry={found.refetch}>
      {shown.length === 0 ? (
        <StateView state={{ kind: "empty", message: filters.state === DECISION_STATES.open ? t("empty") : t("emptyFound") }} />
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
                  accessor: (decision: ProjectDecision) => (
                    <Text size="sm" lineClamp={2} miw={220}>
                      <bdi>
                        <Inlines inline={parseInline(decision.title)} />
                      </bdi>
                    </Text>
                  ),
                },
                { key: "state", header: t("columns.status"), accessor: (decision: ProjectDecision) => <DecisionState decision={decision} /> },
                { key: "labels", header: t("columns.labels"), accessor: (decision: ProjectDecision) => <DecisionLabels decision={decision} labels={labels.of(decision.projectId)} /> },
                ...(showProject ? [{ key: "projectName", header: t("columns.project") }] : []),
                { key: "run", header: t("columns.run"), accessor: (decision: ProjectDecision) => <Words text={decision.run} /> },
                { key: "item", header: t("columns.item"), accessor: (decision: ProjectDecision) => <Words text={decision.item} /> },
                { key: "created", header: t("columns.created"), accessor: (decision: ProjectDecision) => <Text size="sm" style={{ whiteSpace: "nowrap" }}>{format.dateTime(decision.created)}</Text> },
                // Open decisions have no answer, so its columns come only with a list that holds answered ones.
                ...(filters.state === DECISION_STATES.open
                  ? []
                  : [
                      { key: "answer", header: t("card.answer"), accessor: (decision: ProjectDecision) => <Text size="sm" lineClamp={2}>{decision.answer}</Text> },
                      { key: "by", header: t("card.by") },
                      { key: "answeredAt", header: t("card.answered"), accessor: (decision: ProjectDecision) => (decision.answeredAt === "" ? "" : format.dateTime(decision.answeredAt)) },
                    ]),
                {
                  key: "actions",
                  header: tCommon("columns.actions"),
                  accessor: (decision: ProjectDecision) => (
                    <Group gap={4} wrap="nowrap">
                      <DecisionActions decision={decision} onOpen={openCard} />
                      <FullView decision={decision} onFull={openFull} />
                    </Group>
                  ),
                },
              ]}
              card={decisionCard}
            />
          </Stack>
        ))
      )}
      </QueryState>
      {noticed.decisions.length > 0 && <Notices notices={noticed.decisions} showProject={showProject} />}
      <DecisionReader decisions={shown} openKey={opened?.key ?? null} onOpen={openKey} startAnswer={opened?.answer} surface={opened?.full === true ? READER_SURFACES.full : READER_SURFACES.dialog} />
    </Stack>
  );
};
