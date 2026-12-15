import type { OverviewRun, ProjectsOverview } from "@contracts/projects";
import { PROJECT_PATHS } from "@contracts/projects";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Anchor, Group, Skeleton, Stack, Text } from "@mantine/core";
import { getJson } from "@shared/api/client";
import { useFormat } from "@shared/format";
import { projectTabPath } from "@shared/project-tabs";
import { IconClipboardList, IconGavel, IconHistory, IconPlayerPlay } from "@tabler/icons-react";
import { useQuery } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

const ICON = 14;

const useOverview = () => useQuery({ queryKey: QUERY_KEYS.projectsOverview, queryFn: () => getJson<ProjectsOverview>(PROJECT_PATHS.overview) });

/** One line of a project's card: an icon, then a link to what it names. The card opens the project, so a press here stays the link's own. */
const Line = ({ icon, to, strong = false, children }: Readonly<{ icon: ReactNode; to: string; strong?: boolean; children: ReactNode }>) => (
  <Group gap={6} wrap="nowrap" {...(strong ? {} : { c: "dimmed" })}>
    {icon}
    <Anchor component={Link} to={to} size="xs" c="inherit" fw={strong ? 600 : 400} truncate onClick={(event) => { event.stopPropagation(); }}>
      {children}
    </Anchor>
  </Group>
);

/** What goes on in a ready project: the shifts running, what waits for the person, or when its last shift worked. */
export const ProjectNow = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const format = useFormat();
  const overview = useOverview();
  const now = overview.data?.projects.find((project) => project.projectId === projectId);
  if (now === undefined) {
    if (!overview.isPending) return null;
    return (
      <Stack gap={6} aria-hidden>
        <Skeleton h={12} w="80%" />
        <Skeleton h={12} w="55%" />
      </Stack>
    );
  }
  const progress = (run: OverviewRun) => ({ run: run.run, done: run.itemsDone, total: run.items });
  return (
    <Stack gap={4} data-testid="project-now">
      {now.running.map((run) => (
        <Line key={run.link} strong icon={<IconPlayerPlay size={ICON} color="var(--mantine-color-teal-6)" style={{ flex: "none" }} />} to={run.link}>
          {t("now.running", progress(run))}
        </Line>
      ))}
      {now.running.length === 0 && now.lastRun !== null && (
        <Line icon={<IconHistory size={ICON} style={{ flex: "none" }} />} to={now.lastRun.link}>
          {[now.lastRun.lastActivityAt === null ? null : format.dateTime(now.lastRun.lastActivityAt), now.lastRun.run].filter((part) => part !== null).join(" · ")}
        </Line>
      )}
      {now.openDecisions.total > 0 && (
        <Line strong icon={<IconGavel size={ICON} color="var(--mantine-color-blue-6)" style={{ flex: "none" }} />} to={projectTabPath(projectId, "decisions")}>
          {t("now.decisions", { count: now.openDecisions.total })}
        </Line>
      )}
      {now.plansWaiting.length > 0 && (
        <Line icon={<IconClipboardList size={ICON} style={{ flex: "none" }} />} to={projectTabPath(projectId, "plans")}>
          {t("now.plans", { count: now.plansWaiting.length })}
        </Line>
      )}
      {now.running.length === 0 && now.lastRun === null && now.openDecisions.total === 0 && now.plansWaiting.length === 0 && (
        <Text size="xs" c="dimmed">
          {t("now.nothing")}
        </Text>
      )}
    </Stack>
  );
};
