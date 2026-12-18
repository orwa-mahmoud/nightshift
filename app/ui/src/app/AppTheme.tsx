import { DEFAULT_APPEARANCE } from "@contracts/settings";
import { applyTextScale, CORNER_SCALE, CORNER_SCALE_VAR, cssVariablesResolver, themeWith } from "@core/theme";
import { MantineProvider } from "@mantine/core";
import { useSettings } from "@shared/settings/use-settings";
import { type ReactNode, useEffect, useMemo } from "react";
import { useTranslation } from "react-i18next";

/**
 * The theme in the person's look. Until their settings arrive the app draws in its own look, so
 * nothing waits on them. Text size and fixed corners ride on root variables; contrast and motion on
 * root flags the global styles read.
 */
export const AppTheme = ({ children }: Readonly<{ children: ReactNode }>) => {
  const settings = useSettings().data?.settings ?? DEFAULT_APPEARANCE;
  const { colors, corners, density, contrast, motion, textScale } = settings;
  const { primary, secondary } = colors;
  const { t } = useTranslation();
  const closeLabel = t("actions.close");
  const theme = useMemo(() => themeWith({ colors: { primary, secondary }, corners, density }, closeLabel), [primary, secondary, corners, density, closeLabel]);

  useEffect(() => {
    const root = document.documentElement;
    applyTextScale(textScale);
    root.style.setProperty(CORNER_SCALE_VAR, String(CORNER_SCALE[corners]));
    root.dataset.contrast = contrast;
    root.dataset.motion = motion;
  }, [textScale, corners, contrast, motion]);

  return (
    <MantineProvider theme={theme} cssVariablesResolver={cssVariablesResolver} defaultColorScheme="auto">
      {children}
    </MantineProvider>
  );
};
