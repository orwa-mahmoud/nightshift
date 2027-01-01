import { NAMESPACES } from "@core/constants";
import { Text, UnstyledButton } from "@mantine/core";
import { PROFILES_GROUP } from "@shared/catalogs/profile-path";
import { ALERTS_GROUP } from "@shared/more-pages";
import { IconAdjustmentsHorizontal, IconApps, IconBell, IconLayersSubtract, IconListCheck, IconMasksTheater, IconMessages, IconMicrophone, IconPalette, type TablerIcon } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import classes from "./settings.module.css";

/** The groups the settings are in, what a person changes often first. */
export const GROUPS = { look: "look", profiles: PROFILES_GROUP, models: "models", shifts: "shifts", chat: "chat", characters: "characters", voice: "voice", alerts: ALERTS_GROUP, app: "app" } as const;
export type SettingsGroup = (typeof GROUPS)[keyof typeof GROUPS];

const ICONS: Readonly<Record<SettingsGroup, TablerIcon>> = {
  [GROUPS.look]: IconPalette,
  [GROUPS.profiles]: IconLayersSubtract,
  [GROUPS.models]: IconAdjustmentsHorizontal,
  [GROUPS.shifts]: IconListCheck,
  [GROUPS.chat]: IconMessages,
  [GROUPS.characters]: IconMasksTheater,
  [GROUPS.voice]: IconMicrophone,
  [GROUPS.alerts]: IconBell,
  [GROUPS.app]: IconApps,
};

/** The menu beside the settings: each group a press that shows it. None is current while a search shows them all. */
export const GroupMenu = ({ current, onChoose }: Readonly<{ current: SettingsGroup | null; onChoose: (group: SettingsGroup) => void }>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  return (
    <nav className={classes.menu} aria-label={t("groups.label")} data-testid="settings-menu">
      {Object.values(GROUPS).map((group) => {
        const GroupIcon = ICONS[group];
        return (
          <UnstyledButton key={group} className={classes.menuEntry} data-active={group === current} aria-current={group === current ? "page" : undefined} onClick={() => { onChoose(group); }}>
            <GroupIcon size={18} aria-hidden />
            <Text size="sm" fw={500}>
              {t(`groups.${group}.name`)}
            </Text>
          </UnstyledButton>
        );
      })}
    </nav>
  );
};
