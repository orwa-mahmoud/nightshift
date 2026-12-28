import { useListColumns } from "@shared/table/list-columns";
import type { ScheduleSummary } from "@contracts/schedules";
import { NAMESPACES } from "@core/constants";
import { Alert, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { useViewParam } from "@shared/hooks/use-view-param";
import { useProjectNames } from "@shared/project-names";
import { CatalogTable } from "@shared/table/CatalogTable";
import { useReturnFocus } from "@shared/hooks/use-return-focus";
import { InPageBar, PageHeading, PagePrimary } from "@shared/ui/PageActions";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { IconCalendarRepeat, IconHistory, IconCalendarTime } from "@tabler/icons-react";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSearchParams } from "react-router";
import { scheduleKeyOf, useSchedules } from "./api";
import { SCHEDULE_PRESET_PARAMS } from "@shared/schedules/paths";
import { ScheduleDialogForm } from "./ScheduleDialogForm";
import { EveryRun } from "./runs";
import { ScheduleDialog } from "./ScheduleDialog";
import { ScheduleCard, scheduleColumnsOf } from "./schedule-list";
import { useScheduleActions } from "./use-schedule-actions";

/** What the page shows: the schedules set up, or every run they had. */
const VIEWS = ["schedules", "runs"] as const;

/** Every schedule, the person's and each project's, with when it runs next, and in its own view every run of them all. */
export const SchedulesPage = () => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const shared = useListColumns();
  const format = useFormat();
  const schedules = useSchedules();
  const [params, setParams] = useSearchParams();
  const presetProject = params.get(SCHEDULE_PRESET_PARAMS.project);
  const presetPlan = params.get(SCHEDULE_PRESET_PARAMS.plan);
  const preset = presetProject !== null && presetPlan !== null ? { projectId: presetProject, plan: presetPlan } : null;
  const [adding, setAdding] = useState(preset !== null);
  useReturnFocus(adding);
  const [openKey, setOpenKey] = useState<string | null>(null);
  const [editing, setEditing] = useState<ScheduleSummary | null>(null);
  useReturnFocus(editing !== null);
  const [view, show] = useViewParam<(typeof VIEWS)[number]>("view", VIEWS);
  const list = schedules.data?.schedules ?? [];
  const projectNames = useProjectNames();
  const projectName = useCallback(
    (schedule: Pick<ScheduleSummary, "projectId"> & Partial<Pick<ScheduleSummary, "projectPath">>) => (schedule.projectId === null ? t("person") : (projectNames.get(schedule.projectId) ?? schedule.projectPath ?? "")),
    [t, projectNames],
  );
  const scheduleCard = useCallback((schedule: ScheduleSummary) => <ScheduleCard schedule={schedule} where={projectName(schedule)} />, [projectName]);
  useScheduleActions(list, setOpenKey);

  const opened = list.find((schedule) => scheduleKeyOf(schedule) === openKey) ?? null;
  return (
    <Stack gap="lg">
      <PageHeading name={t("table")} />
      <InPageBar slot="sections">
        <ViewSwitch inBar label={t("table")} value={view} onChange={show} options={VIEWS.map((value) => ({ value, label: t(`tabs.${value}`), icon: value === "runs" ? <IconHistory size={16} /> : <IconCalendarRepeat size={16} /> }))} />
      </InPageBar>
      <PagePrimary label={t("add")} onClick={() => { setAdding(true); }} />
      {(schedules.data?.problems.length ?? 0) > 0 && (
        <Alert color="orange" variant="light">
          <Text size="sm">{t("problems")}</Text>
          {schedules.data?.problems.map((problem) => (
            <Text key={problem.file} size="xs" ff="monospace" dir="ltr">
              {problem.file}: {problem.reason}
            </Text>
          ))}
        </Alert>
      )}
      <Text size="sm" c="dimmed">
        {t("onlyWhileOpen")}
      </Text>
      {view === "runs" && <EveryRun whereOf={projectName} onOpen={setOpenKey} />}
      {view === "schedules" && (
      <QueryState isPending={schedules.isPending} error={schedules.error} hasData={schedules.data !== undefined} onRetry={() => void schedules.refetch()}>
        {list.length === 0 ? (
          <StateView state={{ kind: "empty", icon: IconCalendarTime, title: t("emptyTitle"), message: t("empty"), action: { label: t("add"), onClick: () => { setAdding(true); } } }} />
        ) : (
          <CatalogTable<ScheduleSummary>
            tableId="schedules"
            label={t("table")}
            rows={list}
            rowKey={scheduleKeyOf}
            onRowClick={(schedule) => { setOpenKey(scheduleKeyOf(schedule)); }}
            columns={scheduleColumnsOf(t, format, shared, projectName)}
            card={scheduleCard}
          />
        )}
      </QueryState>
      )}
      {/* Mounted only while open, so each new schedule starts from an empty form. */}
      {adding && (
        <ScheduleDialogForm
          opened
          preset={preset}
          onClose={() => {
            setAdding(false);
            if (preset !== null) setParams({}, { replace: true });
          }}
        />
      )}
      {editing !== null && <ScheduleDialogForm opened schedule={editing} onClose={() => { setEditing(null); }} />}
      <ScheduleDialog
        schedule={opened}
        where={opened === null ? "" : projectName(opened)}
        onClose={() => { setOpenKey(null); }}
        onEdit={() => { setEditing(opened); setOpenKey(null); }}
        onEveryRun={() => { setOpenKey(null); show("runs"); }}
      />
    </Stack>
  );
};
