import type { DecisionsResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import { PROJECT_STATES } from "@contracts/projects";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { ActionIcon, Group, Stack, Text, Title, Tooltip } from "@mantine/core";
import { CatalogTable } from "@shared/table/CatalogTable";
import { IconArrowsMaximize, IconGavel } from "@tabler/icons-react";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useAction } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { readableMarkdown } from "@shared/ui/readable-markdown";
import { StateView } from "@shared/ui/StateView";
import { useProjects } from "@shared/projects/use-projects";
import { DECISION_OPEN, decisionKey, type ProjectDecision, useDecisionAnswer } from "@shared/decisions/answer";
import { DecisionReader } from "@shared/decisions/DecisionView";
import { READER_SURFACES } from "@shared/records/RecordReader";
import { useQueries } from "@tanstack/react-query";
import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";

/** The requested project's decisions, or all ready projects' decisions. */
export const useProjectDecisions = (projectId?: string) => {
  const list = useProjects();
  const projects = list.data?.projects.filter((project) =>
    projectId === undefined ? project.state === PROJECT_STATES.ready : project.id === projectId,
  ) ?? [];
  const results = useQueries({
    queries: projects.map((project) => ({
      queryKey: QUERY_KEYS.decisions(project.id),
      queryFn: () => getJson<DecisionsResponse>(fillPath(PLAN_PATHS.decisions, { projectId: project.id })),
    })),
  });
  const decisions: ProjectDecision[] = results.flatMap((result, index) => {
    const project = projects[index];
    if (project === undefined || result.data === undefined) return [];
    return result.data.decisions.map((decision) => ({ ...decision, projectId: project.id, projectName: project.name }));
  });
  return {
    decisions,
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

/** One parked decision's card: the question, where it came from and when, and that a click answers it. */
const DecisionCard = ({ decision, showProject, onFull }: Readonly<{ decision: ProjectDecision; showProject: boolean; onFull: (decision: ProjectDecision) => void }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  return (
    <Stack gap="xs" style={{ cursor: "pointer" }} data-testid="decision-card">
      <Group gap={8} wrap="nowrap" align="flex-start">
        <IconGavel size={18} color="var(--mantine-primary-color-filled)" style={{ flex: "none", marginTop: 2 }} />
        <Text fw={600} lineClamp={3}>
          {decision.title}
        </Text>
      </Group>
      <Text size="xs" c="dimmed">
        {[showProject ? decision.projectName : null, decision.run === "" ? null : decision.run, decision.item === "" ? null : decision.item].filter((part) => part !== null).join(" · ")}
      </Text>
      <Group justify="space-between">
        <Text size="xs" c="dimmed">
          {t("columns.created")} {format.dateTime(decision.created)}
        </Text>
        <Group gap={6} wrap="nowrap">
          <Text size="xs" fw={600} c="var(--mantine-primary-color-filled)">
            {t("answer.label")}
          </Text>
          <Tooltip label={tCommon("record.full")}>
            <ActionIcon variant="subtle" size="sm" aria-label={`${tCommon("record.full")}: ${decision.title}`} onClick={(event) => { event.stopPropagation(); onFull(decision); }}>
              <IconArrowsMaximize size={14} />
            </ActionIcon>
          </Tooltip>
        </Group>
      </Group>
    </Stack>
  );
};

/** The open decisions, and the notices apart from them, with a drawer to answer each. */
export const DecisionsList = ({
  tableId,
  decisions,
  showProject,
}: Readonly<{ tableId: string; decisions: readonly ProjectDecision[]; showProject: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const format = useFormat();
  const [opened, setOpened] = useState<{ readonly key: string; readonly full: boolean } | null>(null);
  const openKey = useCallback((key: string | null) => { setOpened((was) => (key === null ? null : { key, full: was?.full ?? false })); }, []);
  const openFull = useCallback((decision: ProjectDecision) => { setOpened({ key: decisionKey(decision), full: true }); }, []);
  const openCard = useCallback((decision: ProjectDecision) => { setOpened({ key: decisionKey(decision), full: false }); }, []);
  const open = decisions.filter((decision) => !decision.notice && decision.status === DECISION_OPEN);
  const notices = decisions.filter((decision) => decision.notice);
  const ids = open.map((decision) => decision.id);
  const decisionCard = useCallback((decision: ProjectDecision) => <DecisionCard decision={decision} showProject={showProject} onFull={openFull} />, [showProject, openFull]);

  useDecisionAnswer(open);

  useAction(
    () => ({
      descriptor: {
        key: "decision.open",
        kind: ACTION_KINDS.navigate,
        description: "Open a parked decision to read it and answer it.",
        arguments: {
          type: "object",
          properties: { decisionId: { type: "string", enum: ids.length === 0 ? [""] : ids, description: "The decision." } },
          required: ["decisionId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: (args) => {
        const decision = open.find((candidate) => candidate.id === args.decisionId) ?? null;
        setOpened(decision === null ? null : { key: decisionKey(decision), full: false });
        // The agent gets what the person now sees: the question, its default and how to undo it.
        return decision === null ? null : { title: decision.title, project: decision.projectName, run: decision.run, item: decision.item, text: readableMarkdown(decision.text) };
      },
    }),
    [ids.join("|")],
  );

  return (
    <Stack gap="md">
      {open.length === 0 ? (
        <StateView state={{ kind: "empty", message: t("empty") }} />
      ) : (
        <CatalogTable<ProjectDecision>
          tableId={tableId}
          label={t("table")}
          rows={open}
          rowKey={decisionKey}
          onRowClick={openCard}
          columns={[
            { key: "title", header: t("columns.title"), sortable: true },
            ...(showProject ? [{ key: "projectName", header: t("columns.project"), sortable: true }] : []),
            { key: "run", header: t("columns.run"), sortable: true },
            { key: "item", header: t("columns.item") },
            { key: "created", header: t("columns.created"), sortable: true, accessor: (decision: ProjectDecision) => format.dateTime(decision.created) },
          ]}
          card={decisionCard}
        />
      )}
      {notices.length > 0 && (
        <Stack gap={4}>
          <Title order={3} size="h4">
            {t("notices")}
          </Title>
          <Text size="xs" c="dimmed">
            {t("noticesHint")}
          </Text>
          {notices.map((notice) => (
            <Text key={decisionKey(notice)} size="sm">
              {notice.title}
            </Text>
          ))}
        </Stack>
      )}
      <DecisionReader decisions={open} openKey={opened?.key ?? null} onOpen={openKey} surface={opened?.full === true ? READER_SURFACES.full : READER_SURFACES.dialog} />
    </Stack>
  );
};
