import { DEFAULT_APPEARANCE } from "@contracts/settings";
import { applyTextScale, CORNER_SCALE, CORNER_SCALE_VAR, cssVariablesResolver, themeWith } from "@core/theme";
import { MantineProvider } from "@mantine/core";
import { useSettings } from "@shared/settings/use-settings";
import { type ReactNode, useEffect, useMemo } from "react";
import { useTranslation } from "react-i18next";

/** The attribute Mantine keeps the colours in use in. */
const SCHEME = "data-mantine-color-scheme";

/** Paper is white, so what is printed takes the light colours; the screen gets the person's back once it is done. */
const usePaperColours = (): void => {
  useEffect(() => {
    const root = document.documentElement;
    let onScreen: string | null = null;
    const toPaper = () => {
      onScreen ??= root.getAttribute(SCHEME);
      root.setAttribute(SCHEME, "light");
    };
    const toScreen = () => {
      if (onScreen !== null) root.setAttribute(SCHEME, onScreen);
      onScreen = null;
    };
    window.addEventListener("beforeprint", toPaper);
    window.addEventListener("afterprint", toScreen);
    return () => {
      window.removeEventListener("beforeprint", toPaper);
      window.removeEventListener("afterprint", toScreen);
    };
  }, []);
};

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
  usePaperColours();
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
