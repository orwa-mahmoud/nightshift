import type { DecisionsResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import type { ProjectsResponse } from "@contracts/projects";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Group, Stack, Text, Title } from "@mantine/core";
import { CatalogTable } from "@shared/table/CatalogTable";
import { IconGavel } from "@tabler/icons-react";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useAction } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { readableMarkdown } from "@shared/ui/readable-markdown";
import { PageName, PageRow } from "@shared/ui/PageActions";
import { StateView } from "@shared/ui/StateView";
import { AnswerDrawer, DECISION_OPEN, type ProjectDecision, useDecisionAnswer } from "@shared/decisions/answer";
import { useQueries } from "@tanstack/react-query";
import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";

/** Every open decision and notice in the given projects, each tagged with its project. */
export const useProjectDecisions = (projects: ProjectsResponse["projects"]) => {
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
    isPending: results.some((result) => result.isPending),
    error: results.find((result) => result.error !== null)?.error ?? null,
    refetch: () => { results.forEach((result) => void result.refetch()); },
  };
};

/** One parked decision's card: the question, where it came from and when, and that a click answers it. */
const DecisionCard = ({ decision, showProject }: Readonly<{ decision: ProjectDecision; showProject: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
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
        <Text size="xs" fw={600} c="var(--mantine-primary-color-filled)">
          {t("answer.label")}
        </Text>
      </Group>
    </Stack>
  );
};

/** The open decisions, and the notices apart from them, with a drawer to answer each. */
export const DecisionsList = ({
  tableId,
  decisions,
  plans,
  showProject,
  name,
}: Readonly<{
  tableId: string;
  decisions: readonly ProjectDecision[];
  plans: readonly string[];
  showProject: boolean;
  /** The page's name, when the list is the page: in the list's toolbar, or above it when nothing waits. */
  name?: string;
}>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const format = useFormat();
  const [opened, setOpened] = useState<ProjectDecision | null>(null);
  const open = decisions.filter((decision) => !decision.notice && decision.status === DECISION_OPEN);
  const notices = decisions.filter((decision) => decision.notice);
  const ids = open.map((decision) => decision.id);
  const decisionCard = useCallback((decision: ProjectDecision) => <DecisionCard decision={decision} showProject={showProject} />, [showProject]);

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
        setOpened(decision);
        // The agent gets what the person now sees: the question, its default and how to undo it.
        return decision === null ? null : { title: decision.title, project: decision.projectName, run: decision.run, item: decision.item, text: readableMarkdown(decision.text) };
      },
    }),
    [ids.join("|")],
  );

  return (
    <Stack gap="md">
      {open.length === 0 ? (
        <>
          {name !== undefined && <PageRow name={name} />}
          <StateView state={{ kind: "empty", message: t("empty") }} />
        </>
      ) : (
        <CatalogTable<ProjectDecision>
          tableId={tableId}
          label={t("table")}
          rows={open}
          rowKey={(decision) => `${decision.projectId}-${decision.id}`}
          onRowClick={setOpened}
          columns={[
            { key: "title", header: t("columns.title"), sortable: true },
            ...(showProject ? [{ key: "projectName", header: t("columns.project"), sortable: true }] : []),
            { key: "run", header: t("columns.run"), sortable: true },
            { key: "item", header: t("columns.item") },
            { key: "created", header: t("columns.created"), sortable: true, accessor: (decision: ProjectDecision) => format.dateTime(decision.created) },
          ]}
          card={decisionCard}
          {...(name === undefined ? {} : { title: <PageName name={name} /> })}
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
            <Text key={`${notice.projectId}-${notice.id}`} size="sm">
              {notice.title}
            </Text>
          ))}
        </Stack>
      )}
      <AnswerDrawer decision={opened} onClose={() => { setOpened(null); }} plans={plans} />
    </Stack>
  );
};
