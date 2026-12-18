import type { NavEntry } from "@shared/nav";
import { IconFolders } from "@tabler/icons-react";
import { PROJECTS_PATHS } from "./paths";

export const projectsNav: NavEntry = {
  id: "projects",
  path: PROJECTS_PATHS.list,
  sectionPath: PROJECTS_PATHS.project,
  icon: IconFolders,
  labelKey: "projects",
};
