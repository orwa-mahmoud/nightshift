import type { AskKey, AskOwnerChange, AskOwnerSettings } from "@contracts/plans";
import { ASK_MODES, ASK_TIMEOUTS } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, NumberInput, SegmentedControl, Select, Text } from "@mantine/core";
import { errorCodeOf } from "@shared/api/client";
import { useAskOwner, useSetAskOwner } from "@shared/decisions/ask-owner";
import { QueryState } from "@shared/ui/QueryState";
import { useTranslation } from "react-i18next";
import { ProjectSettings } from "./ProjectSettings";
import { SettingRow } from "./SettingRow";

/** The three settings of one project or one shift, each changed as soon as it is chosen. */
const AskOwnerRows = ({ projectId, shiftId, scope }: Readonly<{ projectId: string; shiftId: string | null; scope: string }>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { t: tCommon } = useTranslation();
  const settings = useAskOwner(projectId, shiftId);
  const change = useSetAskOwner(projectId, shiftId);
  const set = (next: AskOwnerChange) => { change.mutate(next); };
  /** For a shift, a value of its own can be handed back so the project's answers again. */
  const own = (key: AskKey, current: AskOwnerSettings) =>
    shiftId !== null && current[key].source === "shift" ? (
      <Button size="compact-xs" variant="subtle" onClick={() => { set({ unset: [key] }); }}>
        {t("askOwner.useProject")}
      </Button>
    ) : null;
  const from = (key: AskKey, current: AskOwnerSettings) => {
    if (shiftId === null) return "";
    const source = t(`askOwner.source.${current[key].source}`);
    return ` ${source}`;
  };

  return (
    <QueryState isPending={settings.isPending} error={settings.error} hasData={settings.data !== undefined} onRetry={() => void settings.refetch()}>
      {settings.data !== undefined && (
        <div data-testid="ask-owner-rows" data-scope={scope}>
          <SettingRow label={t("askOwner.mode.label")} hint={`${t("askOwner.mode.hint")}${from("mode", settings.data)}`}>
            {(labelId) => (
              <Group gap="xs">
                <SegmentedControl
                  aria-labelledby={labelId}
                  value={settings.data.mode.value}
                  onChange={(value) => { set({ mode: ASK_MODES.find((mode) => mode === value) ?? "default" }); }}
                  data={ASK_MODES.map((value) => ({ value, label: t(`askOwner.mode.${value}`) }))}
                />
                {own("mode", settings.data)}
              </Group>
            )}
          </SettingRow>
          <SettingRow label={t("askOwner.wait.label")} hint={`${t("askOwner.wait.hint")}${from("waitMinutes", settings.data)}`}>
            {(labelId) => (
              <Group gap="xs">
                <NumberInput
                  key={settings.data.waitMinutes.value}
                  aria-labelledby={labelId}
                  defaultValue={settings.data.waitMinutes.value}
                  min={1}
                  allowDecimal={false}
                  allowNegative={false}
                  w={120}
                  onBlur={(event) => {
                    const minutes = Number(event.currentTarget.value);
                    if (Number.isInteger(minutes) && minutes >= 1 && minutes !== settings.data.waitMinutes.value) set({ waitMinutes: minutes });
                  }}
                />
                {own("waitMinutes", settings.data)}
              </Group>
            )}
          </SettingRow>
          <SettingRow label={t("askOwner.onTimeout.label")} hint={`${t("askOwner.onTimeout.hint")}${from("onTimeout", settings.data)}`}>
            {(labelId) => (
              <Group gap="xs">
                <Select
                  aria-labelledby={labelId}
                  value={settings.data.onTimeout.value}
                  onChange={(value) => { set({ onTimeout: ASK_TIMEOUTS.find((rule) => rule === value) ?? "default" }); }}
                  allowDeselect={false}
                  data={ASK_TIMEOUTS.map((value) => ({ value, label: t(`askOwner.onTimeout.${value}`) }))}
                />
                {own("onTimeout", settings.data)}
              </Group>
            )}
          </SettingRow>
          {change.error !== null && (
            <Text size="sm" c="red" role="alert">
              {tCommon(`errors.${errorCodeOf(change.error)}`)}
            </Text>
          )}
        </div>
      )}
    </QueryState>
  );
};

/**
 * How a shift asks about a decision it parks: whether it opens a live card, how long it waits,
 * and what happens when nobody answers. For a project, and for each of its shifts that is not filed.
 */
export const AskOwnerSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  return (
    <ProjectSettings title={t("askOwner.title")} noProject={t("askOwner.noProject")}>
      {(projectId, shiftId) => <AskOwnerRows projectId={projectId} shiftId={shiftId} scope={shiftId ?? "project"} />}
    </ProjectSettings>
  );
};
