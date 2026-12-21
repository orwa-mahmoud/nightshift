import { HEALTH_STATES } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack } from "@mantine/core";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useViewParam } from "@shared/hooks/use-view-param";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { IconEraser, IconRefresh, IconStethoscope, IconUsers } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useProjectHealth } from "./api";
import { Findings } from "./Findings";
import { Maintenance } from "./Maintenance";
import { Sharing } from "./Sharing";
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

/** One project's health, from its own page: what needs a look first, then its tidying and what it shares, each a press away. */
export const HealthPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const health = useProjectHealth(projectId);
  const [view, show] = useViewParam<View>("part", Object.values(VIEWS));
  const setUp = health.data?.state !== HEALTH_STATES.notSetUp;
  return (
    <Stack gap="md">
      <Group justify="space-between">
        {setUp ? <ViewSwitch label={t("parts.label")} value={view} onChange={show} options={Object.values(VIEWS).map((value) => ({ value, label: t(`parts.${value}`), icon: VIEW_ICONS[value] }))} /> : <span />}
        {(!setUp || view === VIEWS.check) && (
          <Button size="xs" variant="default" leftSection={<IconRefresh size={14} />} loading={health.isFetching} onClick={() => void health.refetch()}>
            {t("refresh")}
          </Button>
        )}
      </Group>
      <div hidden={setUp && view !== VIEWS.check}>
        <Stack gap="md">
          <QueryState isPending={health.isPending} error={health.error} hasData={health.data !== undefined} onRetry={() => void health.refetch()}>
            {health.data !== undefined &&
              (health.data.state === HEALTH_STATES.read ? (
                <Findings health={health.data} />
              ) : (
                <StateView state={health.data.state === HEALTH_STATES.notSetUp ? { kind: "empty", message: t("projects.notSetUp") } : { kind: "failed", message: t("projects.unread") }} />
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
