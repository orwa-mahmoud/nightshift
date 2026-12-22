import type { UpdatesReport } from "@contracts/updates";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Switch, Text } from "@mantine/core";
import { useClick } from "@shared/catalog/use-click";
import { useSettings } from "@shared/settings/use-settings";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { UpdateList } from "@shared/updates/UpdateList";
import { UPDATE_ACTIONS, useUpdates, waiting } from "@shared/updates/use-updates";
import { useTranslation } from "react-i18next";
import { SettingRow } from "./SettingRow";

/** How things stand in one line: the last look failed, nothing was looked up yet, or all is current. */
const standing = (report: UpdatesReport): "failed" | "never" | "current" | null => {
  if (report.failed) return "failed";
  if (waiting(report) > 0) return null;
  return report.checkedAt === null ? "never" : "current";
};

/** What can be updated, looking now, and whether the app looks by itself. */
export const UpdatesSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const updates = useUpdates();
  const report = updates.data;
  const looks = useSettings().data?.settings.updateChecks ?? true;
  const { call, busy, error } = useClick();
  const seen = report?.screens.version ?? null;
  const state = report === undefined ? null : standing(report);
  return (
    <Section title={t("updates.title")}>
      <SettingRow label={t("updates.look")} hint={t("updates.lookHint")} alignTop>
        {(labelId) => (
          <Stack gap="md">
            <QueryState isPending={updates.isPending} error={updates.error} hasData={report !== undefined} onRetry={() => void updates.refetch()}>
              {report !== undefined && <UpdateList report={report} />}
            </QueryState>
            {state !== null && <Text size="sm">{t(`updates.${state}`)}</Text>}
            {seen !== null && (
              <Text size="xs" c="dimmed">
                {t("updates.screens", { version: seen })}
              </Text>
            )}
            <Group justify="flex-end">
              <Button variant="default" aria-describedby={labelId} loading={busy === UPDATE_ACTIONS.check} onClick={() => { call(UPDATE_ACTIONS.check, {}); }}>
                {t("updates.check")}
              </Button>
            </Group>
          </Stack>
        )}
      </SettingRow>
      <SettingRow label={t("updates.automatic")} hint={t("updates.automaticHint")}>
        {(labelId) => (
          <Group justify="flex-end">
            <Switch aria-labelledby={labelId} checked={looks} onChange={(event) => { call(UPDATE_ACTIONS.automatic, { on: event.currentTarget.checked }); }} />
          </Group>
        )}
      </SettingRow>
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </Section>
  );
};
