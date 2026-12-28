import { NAMESPACES } from "@core/constants";
import { Sharing } from "@features/sharing/Sharing";
import { useViewParam } from "@shared/hooks/use-view-param";
import { PROJECT_PART_PARAM, SETTINGS_PARTS, type SettingsPart } from "@shared/project-tabs";
import { PROJECT_SETTINGS } from "@shared/settings/rules";
import { RuleSettings } from "@shared/settings/RuleSettings";
import { Section } from "@shared/ui/Section";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { Group, Stack } from "@mantine/core";
import { IconAdjustmentsHorizontal, IconUsers } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

const ICON = 14;
const PART_ICONS: Readonly<Record<SettingsPart, ReactNode>> = {
  [SETTINGS_PARTS.rules]: <IconAdjustmentsHorizontal size={ICON} />,
  [SETTINGS_PARTS.team]: <IconUsers size={ICON} />,
};

/** A project's settings: how its shifts work, and what the people on it get of its records. */
export const ProjectSettingsTab = ({ projectId, opensAt }: Readonly<{ projectId: string; /** The setting a link leads to. */ opensAt: string | null }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const [part, show] = useViewParam<SettingsPart>(PROJECT_PART_PARAM, Object.values(SETTINGS_PARTS));
  return (
    <Stack gap="md">
      <Group>
        <ViewSwitch label={t("settingsParts.label")} value={part} onChange={show} options={Object.values(SETTINGS_PARTS).map((value) => ({ value, label: t(`settingsParts.${value}`), icon: PART_ICONS[value] }))} />
      </Group>
      {part === SETTINGS_PARTS.rules ? <Section><RuleSettings projectId={projectId} place={PROJECT_SETTINGS} opensAt={opensAt} /></Section> : <Sharing projectId={projectId} />}
    </Stack>
  );
};
