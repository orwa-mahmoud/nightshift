import { type LeaveReason, LEAVE_REASONS } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { useComputedColorScheme, useMantineTheme } from "@mantine/core";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import type { FloorPalette } from "./floor-scene";
import { roleKey } from "./replay";

/** The floor's colours from the app's theme, so it follows light and dark. */
export const useFloorPalette = (): FloorPalette => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const theme = useMantineTheme();
  const scheme = useComputedColorScheme("light");
  return useMemo(() => {
    const shade = (color: string, light: number, dark: number) => theme.colors[color]?.[scheme === "dark" ? dark : light] ?? "#888888";
    return {
      labels: {
        plan: t("floor.planBoard"),
        parking: t("floor.parkingBoard"),
        item: (number) => t("floor.item", { number }),
        role: (role, number) => t(`floor.roles.${roleKey(role, number)}`, { lane: number ?? "" }),
        left: Object.fromEntries(Object.values(LEAVE_REASONS).map((reason) => [reason, t(`floor.left.${reason}`)])) as Record<LeaveReason, string>,
      },
      station: {
        waiting: shade("gray", 4, 5),
        blocked: shade("gray", 6, 7),
        working: shade("blue", 5, 6),
        review: shade("violet", 5, 6),
        done: shade("teal", 5, 6),
        stopped: shade("orange", 5, 6),
      },
      paused: scheme === "dark" ? theme.colors.dark[4] : theme.colors.gray[4],
      decision: shade("yellow", 5, 5),
      failed: shade("red", 6, 5),
    };
  }, [theme, scheme, t]);
};
