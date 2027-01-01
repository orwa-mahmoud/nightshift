import type { NavEntry } from "./nav";
import type { PageCrumb } from "./ui/PageActions";
import { IconBrain, IconMasksTheater, IconSignature, IconUserShield } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";

/** Where Settings is, and the group of it to open. */
export const SETTINGS_PATH = "/settings";
export const SETTINGS_GROUP_PARAM = "section";
/** The group of it that holds the limits of the alerts. */
export const ALERTS_GROUP = "alerts";
/** The project whose settings that page shows. */
export const SETTINGS_PROJECT_PARAM = "project";

/** Where each of the pages a person seldom needs is; they are reached from Settings, not from the dock. */
export const MORE_PAGE_PATHS = { characters: "/characters", delegations: "/delegations", attestation: "/attestation", memories: "/memories" } as const;

/** The pages Settings leads to, in order, each with the group of Settings its link is in. */
export const MORE_PAGES = [
  { id: "characters", path: MORE_PAGE_PATHS.characters, icon: IconMasksTheater, labelKey: "characters", group: "characters" },
  { id: "delegations", path: MORE_PAGE_PATHS.delegations, icon: IconUserShield, labelKey: "delegations", group: "app" },
  { id: "attestation", path: MORE_PAGE_PATHS.attestation, icon: IconSignature, labelKey: "attestation", group: "app" },
  { id: "memories", path: MORE_PAGE_PATHS.memories, icon: IconBrain, labelKey: "memories", group: "app" },
] as const satisfies readonly (NavEntry & { readonly group: string })[];
type MorePage = (typeof MORE_PAGES)[number]["id"];

/** The way back up from one of those pages: the part of Settings that leads to it. */
export const useSettingsTrail = (page: MorePage): readonly PageCrumb[] => {
  const { t } = useTranslation();
  const group = MORE_PAGES.find(({ id }) => id === page)?.group ?? "";
  return [{ label: t("nav.settings"), to: `${SETTINGS_PATH}?${new URLSearchParams({ [SETTINGS_GROUP_PARAM]: group }).toString()}` }];
};
