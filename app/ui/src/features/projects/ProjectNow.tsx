import type { ProjectOverview, ProjectsOverview } from "@contracts/projects";
import { PROJECT_PATHS } from "@contracts/projects";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Skeleton, Stack, Text } from "@mantine/core";
import { errorCodeOf, getJson, NETWORK_ERROR } from "@shared/api/client";
import { useFigureWords } from "@shared/computer-use/figure-words";
import { COMPUTER_USE_EVERY_MS } from "@shared/computer-use/figures";
import { projectComputerPath, projectTabPath } from "@shared/project-tabs";
import { OpenFindings, WaitingDecisions } from "@shared/projects/WaitingLines";
import { IconLine, LINE_ICON } from "@shared/ui/IconLine";
import { IconAlertTriangle, IconClipboardList, IconDeviceDesktopAnalytics, IconNotes, IconPlayerPlay, IconUserOff } from "@tabler/icons-react";
import { useQuery } from "@tanstack/react-query";
import { type ReactNode, useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { ProjectStorageLine } from "./ProjectStorageLine";

/** How many drafts, ideas and timed orders wait in a project. */
export const waitingDrafts = (now: ProjectOverview | undefined): number => (now === undefined ? 0 : now.draftsWaiting.drafts + now.draftsWaiting.ideas + now.draftsWaiting.orders);

/** What goes on in each ready project, by its id; `pending` while it is first read. With `live`, it is read again and again for as long as a shift is running. */
export const useProjectsNow = ({ live = false }: Readonly<{ live?: boolean }> = {}) => {
  const overview = useQuery({
    queryKey: QUERY_KEYS.projectsOverview,
    queryFn: ({ signal }) => getJson<ProjectsOverview>(PROJECT_PATHS.overview, signal),
    refetchInterval: ({ state }) => (live && state.data?.projects.some((project) => project.running.length > 0) ? COMPUTER_USE_EVERY_MS : false),
  });
  const byId = useMemo(() => new Map((overview.data?.projects ?? []).map((project) => [project.projectId, project])), [overview.data]);
  const of = useCallback((projectId: string) => byId.get(projectId), [byId]);
  const unreadable = useCallback((projectId: string) => (overview.data?.unreadable ?? []).some((project) => project.projectId === projectId), [overview.data]);
  /** The app answered, and could not tell; an app that does not answer is said once for every page. */
  const failed = overview.isError && errorCodeOf(overview.error) !== NETWORK_ERROR;
  return { of, unreadable, pending: overview.isPending, failed, retry: () => void overview.refetch() };
};

/** What is wrong with a project's files, leading to its Health. */
const NeedsRepair = ({ projectId, children }: Readonly<{ projectId: string; children: ReactNode }>) => (
  <IconLine strong icon={<IconAlertTriangle size={LINE_ICON} color="var(--mantine-color-orange-6)" style={{ flex: "none" }} />} to={projectTabPath(projectId, "health")}>
    {children}
  </IconLine>
);

/** The shifts running in a project; with `wraps`, on as many lines as their names need. */
export const ProjectShifts = ({ now, wraps = false }: Readonly<{ now: ProjectOverview; wraps?: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  return now.running.map((shift) => (
    <IconLine key={shift.link} strong wraps={wraps} count={t("now.itemsDone", { done: shift.itemsDone, total: shift.items })} icon={shift.nobodyAtWork ? <IconUserOff size={LINE_ICON} color="var(--mantine-color-red-6)" style={{ flex: "none" }} /> : <IconPlayerPlay size={LINE_ICON} color="var(--mantine-color-teal-6)" style={{ flex: "none" }} />}>
      <span title={shift.shift}>{t(shift.nobodyAtWork ? "now.deserted" : "now.running", { shift: shift.shift })}</span>
    </IconLine>
  ));
};

/** What a project's running shifts use of the computer together; nothing while none runs, before the first figures, or with a core that does not tell. */
export const ProjectComputer = ({ now }: Readonly<{ now: ProjectOverview }>) => {
  const { line } = useFigureWords();
  const figures = now.computer == null ? "" : line(now.computer, now.computer);
  if (figures === "") return null;
  return (
    <IconLine icon={<IconDeviceDesktopAnalytics size={LINE_ICON} style={{ flex: "none" }} />} to={projectComputerPath(now.projectId)}>
      {figures}
    </IconLine>
  );
};

/** The decisions a project has waiting. */
export const ProjectDecisions = ({ now }: Readonly<{ now: ProjectOverview }>) => <WaitingDecisions count={now.openDecisions.total} to={projectTabPath(now.projectId, "decisions")} />;

/** The findings a project's snag logs leave open. */
export const ProjectFindings = ({ now }: Readonly<{ now: ProjectOverview }>) => <OpenFindings count={now.openFindings.total} to={projectTabPath(now.projectId, "findings")} />;

/** The shifts a project has planned and not started. */
export const ProjectPlans = ({ now }: Readonly<{ now: ProjectOverview }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  if (now.plansWaiting.length === 0) return null;
  return (
    <IconLine icon={<IconClipboardList size={LINE_ICON} style={{ flex: "none" }} />} to={projectTabPath(now.projectId, "plans")}>
      {t("now.plans", { count: now.plansWaiting.length })}
    </IconLine>
  );
};

/** The drafts, ideas and timed orders a project keeps for later. */
export const ProjectDrafts = ({ now }: Readonly<{ now: ProjectOverview }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const waiting = waitingDrafts(now);
  if (waiting === 0) return null;
  return (
    <IconLine icon={<IconNotes size={LINE_ICON} style={{ flex: "none" }} />} to={projectTabPath(now.projectId, "drafts")}>
      {t("now.drafts", { count: waiting })}
    </IconLine>
  );
};

/** What goes on in a ready project, on its card. */
export const ProjectNow = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const projects = useProjectsNow();
  const now = projects.of(projectId);
  const storage = <ProjectStorageLine projectId={projectId} />;
  if (now === undefined) {
    if (projects.unreadable(projectId)) {
      return (
        <Stack gap={4}>
          <NeedsRepair projectId={projectId}>{t("now.unreadable")}</NeedsRepair>
          {storage}
        </Stack>
      );
    }
    if (!projects.pending) return storage;
    return (
      <Stack gap={4}>
        <Stack gap={6} aria-hidden>
          <Skeleton h={12} w="80%" />
          <Skeleton h={12} w="55%" />
        </Stack>
        {storage}
      </Stack>
    );
  }
  const quiet = !now.settingsDamaged && now.running.length === 0 && now.openDecisions.total === 0 && now.openFindings.total === 0 && now.plansWaiting.length === 0 && waitingDrafts(now) === 0;
  return (
    <Stack gap={4} data-testid="project-now">
      {now.settingsDamaged && <NeedsRepair projectId={projectId}>{t("now.damaged")}</NeedsRepair>}
      <ProjectShifts now={now} />
      <ProjectComputer now={now} />
      <ProjectPlans now={now} />
      <ProjectDecisions now={now} />
      <ProjectFindings now={now} />
      <ProjectDrafts now={now} />
      {quiet && (
        <Text size="xs" c="dimmed">
          {t(now.lastShift === null ? "now.nothing" : "now.idle")}
        </Text>
      )}
      {storage}
    </Stack>
  );
};
