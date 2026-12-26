import { HEALTH_STATES } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, Stack, Text } from "@mantine/core";
import { projectSetUpPath } from "@shared/project-tabs";
import { useRecordsFolder } from "@shared/projects/RecordsFolder";
import { projectById, recordsOf, useProjects } from "@shared/projects/use-projects";
import { usePathInWords } from "@shared/projects/use-shown-path";
import { PageAction } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useViewParam } from "@shared/hooks/use-view-param";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { IconEraser, IconRefresh, IconStethoscope, IconUsers } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { useProjectHealth } from "./api";
import { Findings } from "./Findings";
import { Maintenance } from "./Maintenance";
import { Sharing } from "./Sharing";
import { Storage, type WithArchiving } from "./Storage";
import { SupportFile } from "./SupportFile";

/** The parts of a project's health: what needs a look, what can be tidied away, and what it shares through Git. */
const VIEWS = { check: "check", tidy: "tidy", sharing: "sharing" } as const;
type View = (typeof VIEWS)[keyof typeof VIEWS];
const ICON = 14;
const VIEW_ICONS: Readonly<Record<View, ReactNode>> = {
  [VIEWS.check]: <IconStethoscope size={ICON} />,
  [VIEWS.tidy]: <IconEraser size={ICON} />,
  [VIEWS.sharing]: <IconUsers size={ICON} />,
};

/** Which records folder is in use while the person's own choice and the project's link name two. */
const TwoFolders = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const records = recordsOf(projectById(useProjects().data, projectId));
  const open = useRecordsFolder();
  const written = usePathInWords();
  if (records?.other == null) return null;
  return (
    <Alert color="blue" variant="light" data-testid="records-differ">
      <Stack gap="xs" align="flex-start">
        <Text size="sm">{t("records.inUse", { folder: written(records.folder), other: written(records.other) })}</Text>
        {open !== null && <Button size="compact-sm" variant="default" onClick={() => { open(projectId); }}>{t("records.change")}</Button>}
      </Stack>
    </Alert>
  );
};

/** One project's health, from its own page: what needs a look first, then its tidying and what it shares, each a press away. */
export const HealthPanel = ({ projectId, withArchiving: WithArchiving }: Readonly<{ projectId: string; /** Archives a finished shift whose worktrees take much room. */ withArchiving: WithArchiving }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const health = useProjectHealth(projectId);
  const navigate = useNavigate();
  const [view, show] = useViewParam<View>("part", Object.values(VIEWS));
  const setUp = health.data?.state !== HEALTH_STATES.notSetUp;
  return (
    <Stack gap="md">
      {(!setUp || view === VIEWS.check) && <PageAction label={t("refresh")} icon={<IconRefresh size={16} />} disabled={health.isFetching} onClick={() => void health.refetch()} />}
      <Group justify="space-between">
        {setUp ? <ViewSwitch label={t("parts.label")} value={view} onChange={show} options={Object.values(VIEWS).map((value) => ({ value, label: t(`parts.${value}`), icon: VIEW_ICONS[value] }))} /> : <span />}
        {health.isFetching && health.data !== undefined && (!setUp || view === VIEWS.check) && <Text size="sm" c="dimmed" role="status">{t("checking")}</Text>}
      </Group>
      <div hidden={setUp && view !== VIEWS.check}>
        <Stack gap="md">
          <TwoFolders projectId={projectId} />
          <QueryState isPending={health.isPending} error={health.error} hasData={health.data !== undefined} onRetry={() => void health.refetch()}>
            {health.data !== undefined &&
              (health.data.state === HEALTH_STATES.read ? (
                <Findings health={health.data} />
              ) : (
                <StateView
                  state={
                    health.data.state === HEALTH_STATES.notSetUp
                      ? { kind: "empty", message: t("notSetUp"), action: { label: t("setUp"), onClick: () => { void navigate(projectSetUpPath(projectId)); } } }
                      : { kind: "failed", message: t("unread"), onRetry: () => { void health.refetch(); } }
                  }
                />
              ))}
          </QueryState>
          {setUp && <SupportFile projectId={projectId} />}
        </Stack>
      </div>
      {/* Each part loads on its own, at once, and stays while another shows, so its actions stay reachable. */}
      {setUp && (
        <>
          <div hidden={view !== VIEWS.tidy}>
            <Stack gap="md">
              <WithArchiving projectId={projectId}>{(archiving) => <Storage projectId={projectId} archiving={archiving} />}</WithArchiving>
              <Maintenance projectId={projectId} />
            </Stack>
          </div>
          <div hidden={view !== VIEWS.sharing}>
            <Sharing projectId={projectId} />
          </div>
        </>
      )}
    </Stack>
  );
};
