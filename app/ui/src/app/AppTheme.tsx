import { DEFAULT_APPEARANCE } from "@contracts/settings";
import { applyTextScale, CORNER_SCALE, CORNER_SCALE_VAR, cssVariablesResolver, themeWith } from "@core/theme";
import { MantineProvider } from "@mantine/core";
import { useSettings } from "@shared/settings/use-settings";
import { type ReactNode, useEffect, useMemo } from "react";

/**
 * The theme in the person's look. Until their settings arrive the app draws in its own look, so
 * nothing waits on them. Text size and fixed corners ride on root variables; contrast and motion on
 * root flags the global styles read.
 */
export const AppTheme = ({ children }: Readonly<{ children: ReactNode }>) => {
  const settings = useSettings().data?.settings ?? DEFAULT_APPEARANCE;
  const { colors, corners, density, contrast, motion, textScale } = settings;
  const { primary, secondary } = colors;
  const theme = useMemo(() => themeWith({ colors: { primary, secondary }, corners, density }), [primary, secondary, corners, density]);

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
