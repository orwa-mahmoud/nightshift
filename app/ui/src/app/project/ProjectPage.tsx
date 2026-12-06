import { ACTION_KINDS } from "@contracts/catalog";
import { DecisionsPanel } from "@features/decisions/DecisionsPanel";
import { HistoryPanel } from "@features/history/HistoryPanel";
import { PlansPanel } from "@features/plans/PlansPanel";
import { RunsPanel } from "@features/runs/RunsPanel";
import { Button, Stack, Tabs } from "@mantine/core";
import { SESSION_PURPOSES, type SessionPurpose } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { useChatPanel } from "@shared/chat/panel";
import { clickCall, useAction, useCatalog } from "@shared/catalog/context";
import { reportError } from "@shared/api/report-error";
import { isProjectTab, PROJECT_TAB_PARAM, PROJECT_TABS, type ProjectTab } from "@shared/project-tabs";
import { PageActions, PageTitle } from "@shared/ui/PageActions";
import { IconMessagePlus } from "@tabler/icons-react";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { useParams, useSearchParams } from "react-router";
import { useProjects } from "@shared/projects/use-projects";

/** One project: its runs, plans, decisions and history, each a tab. */
export const ProjectPage = () => {
  const { t } = useTranslation();
  const { projectId = "" } = useParams();
  const [search, setSearch] = useSearchParams();
  const requested = search.get(PROJECT_TAB_PARAM);
  const tab: ProjectTab = isProjectTab(requested) ? requested : "runs";
  const projects = useProjects();
  const project = projects.data?.projects.find((candidate) => candidate.id === projectId);
  const show = (next: ProjectTab) => { setSearch((current) => ({ ...Object.fromEntries(current), [PROJECT_TAB_PARAM]: next }), { replace: true }); };
  const { t: tChat } = useTranslation(NAMESPACES.chat);
  const panel = useChatPanel();
  const catalog = useCatalog();
  const purposes = [SESSION_PURPOSES.plan, SESSION_PURPOSES.run, SESSION_PURPOSES.review] as const;

  useAction(
    () => ({
      descriptor: {
        key: "project.session",
        kind: ACTION_KINDS.navigate,
        description: "Open a new session about the open project in the panel: to plan work, run a plan, or review a finished run.",
        arguments: {
          type: "object",
          properties: { purpose: { type: "string", enum: [...purposes], description: "What the session is for." } },
          required: ["purpose"],
          additionalProperties: false,
        },
      },
      isAvailable: () => project !== undefined,
      run: (args) => { panel.open({ sessionId: null, purpose: args.purpose as SessionPurpose, projectId }); },
    }),
    [projectId, project !== undefined, panel.open],
  );

  useAction(
    () => ({
      descriptor: {
        key: "project.tab",
        kind: ACTION_KINDS.navigate,
        description: "Show one part of the open project: its runs, plans, decisions or history.",
        arguments: {
          type: "object",
          properties: { tab: { type: "string", enum: [...PROJECT_TABS], description: "The part to show." } },
          required: ["tab"],
          additionalProperties: false,
        },
      },
      run: (args) => { show(args.tab as ProjectTab); },
    }),
    [setSearch],
  );

  return (
    <QueryState isPending={projects.isPending} error={projects.error} onRetry={() => void projects.refetch()}>
      {project === undefined ? (
        <StateView state={{ kind: "failed", message: t("project.missing") }} />
      ) : (
        <Stack gap="md">
          <PageTitle name={project.name} />
          <PageActions label={tChat("projectSession.start")} icon={<IconMessagePlus size={16} />}>
            {(close) => (
              <Stack gap={4}>
                {purposes.map((purpose) => (
                  <Button
                    key={purpose}
                    variant="light"
                    justify="start"
                    fullWidth
                    onClick={() => {
                      close();
                      void catalog.execute(clickCall("project.session", { purpose })).catch((error: unknown) => { reportError(error, "project.session"); });
                    }}
                  >
                    {tChat(`projectSession.${purpose}`)}
                  </Button>
                ))}
              </Stack>
            )}
          </PageActions>
          <Tabs value={tab} onChange={(value) => { if (isProjectTab(value)) show(value); }} keepMounted={false}>
            <Tabs.List>
              {PROJECT_TABS.map((value) => (
                <Tabs.Tab key={value} value={value}>
                  {t(`project.tabs.${value}`)}
                </Tabs.Tab>
              ))}
            </Tabs.List>
            <Tabs.Panel value="runs" pt="md">
              <RunsPanel projectId={projectId} />
            </Tabs.Panel>
            <Tabs.Panel value="plans" pt="md">
              <PlansPanel projectId={projectId} />
            </Tabs.Panel>
            <Tabs.Panel value="decisions" pt="md">
              <DecisionsPanel projectId={projectId} />
            </Tabs.Panel>
            <Tabs.Panel value="history" pt="md">
              <HistoryPanel projectId={projectId} />
            </Tabs.Panel>
          </Tabs>
        </Stack>
      )}
    </QueryState>
  );
};
