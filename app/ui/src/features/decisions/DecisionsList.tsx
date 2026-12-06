import type { Decision, DecisionResponse, DecisionsResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import type { ProjectsResponse } from "@contracts/projects";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button, Drawer, Group, Select, Stack, Text, Textarea, Title } from "@mantine/core";
import { ApiError, getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { clickCall, useAction, useCatalog } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { CatalogTable } from "@shared/table/CatalogTable";
import { readableMarkdown } from "@shared/ui/readable-markdown";
import { StateView } from "@shared/ui/StateView";
import { useQueries, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";

export const ANSWERS = ["approve", "reject", "follow-up", "ignore"] as const;
type Answer = (typeof ANSWERS)[number];
const OPEN = "open";

export interface ProjectDecision extends Decision {
  readonly projectId: string;
  readonly projectName: string;
}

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
    refetch: () => results.forEach((result) => void result.refetch()),
  };
};

export const answerDecision = (projectId: string, decisionId: string, answer: Answer, note: string, plan: string) =>
  sendJson<DecisionResponse>(fillPath(PLAN_PATHS.decision, { projectId, decisionId }), "POST", {
    answer,
    ...(note === "" ? {} : { note }),
    ...(answer === "follow-up" ? { plan } : {}),
  });

const AnswerDrawer = ({ decision, onClose, plans }: Readonly<{ decision: ProjectDecision | null; onClose: () => void; plans: readonly string[] }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const catalog = useCatalog();
  const [answer, setAnswer] = useState<Answer>("approve");
  const [note, setNote] = useState("");
  const [plan, setPlan] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  if (decision === null) return <Drawer opened={false} onClose={onClose} />;
  const send = () => {
    setError(null);
    catalog
      .execute(clickCall("decision.answer", { projectId: decision.projectId, decisionId: decision.id, answer, note, plan: plan ?? "" }))
      .then(
        (receipt) => {
          if (receipt.status === "executed") onClose();
          else setError(receipt.detail ?? receipt.reason ?? receipt.status);
        },
        (cause: unknown) => setError(cause instanceof ApiError ? tCommon(`errors.${cause.code}`) : String(cause)),
      );
  };
  return (
    <Drawer opened onClose={onClose} position="right" size="lg" title={decision.title}>
      <Stack gap="sm">
        <Text size="sm" c="dimmed">
          {decision.projectName} · {decision.run} · {decision.item}
        </Text>
        <Text size="sm" style={{ whiteSpace: "pre-wrap" }} data-testid="decision-text">
          {readableMarkdown(decision.text)}
        </Text>
        <Title order={3} size="h4">
          {t("answer.label")}
        </Title>
        <Select data={ANSWERS.map((value) => ({ value, label: t(`answer.${value}`) }))} value={answer} onChange={(value) => setAnswer((value as Answer | null) ?? "approve")} allowDeselect={false} />
        {answer === "follow-up" && <Select label={t("answer.plan")} data={[...plans]} value={plan} onChange={setPlan} searchable />}
        <Textarea label={t("answer.note")} value={note} onChange={(event) => setNote(event.currentTarget.value)} autosize minRows={2} />
        <Group justify="flex-end">
          <Button onClick={send} disabled={answer === "follow-up" && plan === null}>
            {t("answer.send")}
          </Button>
        </Group>
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      </Stack>
    </Drawer>
  );
};

/** The open decisions, and the notices apart from them, with a drawer to answer each. */
export const DecisionsList = ({
  tableId,
  decisions,
  plans,
  showProject,
}: Readonly<{ tableId: string; decisions: readonly ProjectDecision[]; plans: readonly string[]; showProject: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const format = useFormat();
  const queryClient = useQueryClient();
  const [opened, setOpened] = useState<ProjectDecision | null>(null);
  const open = decisions.filter((decision) => !decision.notice && decision.status === OPEN);
  const notices = decisions.filter((decision) => decision.notice);
  const ids = open.map((decision) => decision.id);

  useAction(
    () => ({
      descriptor: {
        key: "decision.answer",
        kind: ACTION_KINDS.write,
        description: "Answer a parked decision: approve its default, reject it, add a follow-up to a plan, or ignore it.",
        projectArgument: "projectId",
        arguments: {
          type: "object",
          properties: {
            projectId: { type: "string", description: "The project's id." },
            decisionId: { type: "string", enum: ids.length === 0 ? [""] : ids, description: "The decision." },
            answer: { type: "string", enum: [...ANSWERS], description: "The answer." },
            note: { type: "string", description: "A note kept with the answer." },
            plan: { type: "string", description: "For a follow-up, the plan it joins." },
          },
          required: ["projectId", "decisionId", "answer"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: async (args) => {
        const projectId = String(args["projectId"]);
        const result = await answerDecision(projectId, String(args["decisionId"]), args["answer"] as Answer, String(args["note"] ?? ""), String(args["plan"] ?? ""));
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.decisions(projectId) });
        return result;
      },
    }),
    [ids.join("|")],
  );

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
        const decision = open.find((candidate) => candidate.id === args["decisionId"]) ?? null;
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
        <StateView state={{ kind: "empty", message: t("empty") }} />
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
      <AnswerDrawer decision={opened} onClose={() => setOpened(null)} plans={plans} />
    </Stack>
  );
};
