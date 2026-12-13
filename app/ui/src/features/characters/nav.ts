import type { NavEntry } from "@shared/nav";
import { IconMasksTheater } from "@tabler/icons-react";
import { CHARACTERS_PAGE_PATHS } from "./paths";

export const charactersNav: NavEntry = { id: "characters", path: CHARACTERS_PAGE_PATHS.all, icon: IconMasksTheater, labelKey: "characters" };
