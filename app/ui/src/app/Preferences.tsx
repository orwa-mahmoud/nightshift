import { SCRIPT_FONTS } from "@core/fonts";
import { i18n, loadEveryArea } from "@core/i18n";
import { LANGUAGES, languageOf, matchLanguage } from "@core/languages";
import { SECOND_MS } from "@core/time";
import { THEME_MODES } from "@contracts/settings";
import { DirectionProvider, useDirection, useMantineColorScheme } from "@mantine/core";
import { reportError } from "@shared/api/report-error";
import { useSettings } from "@shared/settings/use-settings";
import { type ReactNode, useEffect, useState } from "react";

/** How long the first page waits for the settings; past it, the browser's own language is used until they arrive. */
const SETTINGS_WAIT_MS = 2 * SECOND_MS;

/**
 * Applies the person's theme, language, direction and font; the whole app reads from here. Nothing is
 * drawn before their language is known and its words are there, so no page turns around under the
 * pointer once it shows. An app that does not answer is waited for only briefly.
 */
export const Preferences = ({ children }: Readonly<{ children: ReactNode }>) => {
  const settings = useSettings();
  const { setColorScheme } = useMantineColorScheme();
  const chosen = settings.data?.settings.language ?? null;
  const code = chosen ?? matchLanguage(navigator.languages, LANGUAGES);
  const language = languageOf(code);
  const [dir, setDir] = useState(language.dir);
  const [waited, setWaited] = useState(false);
  const asking = settings.isPending && settings.failureCount === 0 && !waited;
  const [ready, setReady] = useState(false);

  useEffect(() => {
    const theme = settings.data?.settings.theme;
    if (theme !== undefined) setColorScheme(theme === THEME_MODES.system ? "auto" : theme);
  }, [settings.data?.settings.theme, setColorScheme]);

  useEffect(() => {
    const limit = setTimeout(() => { setWaited(true); }, SETTINGS_WAIT_MS);
    return () => { clearTimeout(limit); };
  }, []);

  useEffect(() => {
    if (asking) return;
    const root = document.documentElement;
    root.lang = language.code;
    root.dir = language.dir;
    root.dataset.script = language.script;
    root.style.setProperty("--app-font-family", SCRIPT_FONTS[language.script].stack);
    setDir(language.dir);
    SCRIPT_FONTS[language.script].load?.().catch((error: unknown) => { reportError(error, `font:${language.script}`); });
    if (i18n.language === language.code) {
      setReady(true);
      return;
    }
    i18n
      .changeLanguage(language.code)
      .catch((error: unknown) => { reportError(error, `language:${language.code}`); })
      .finally(() => { setReady(true); });
  }, [asking, language]);

  // After the page's own reads, which its parts asked for as they appeared.
  useEffect(() => {
    if (ready) loadEveryArea().catch((error: unknown) => { reportError(error, `words:${language.code}`); });
  }, [ready, language.code]);

  return (
    <DirectionProvider initialDirection={dir} detectDirection={false}>
      <DirectionSync dir={dir} />
      {ready && children}
    </DirectionProvider>
  );
};

/** Keeps Mantine's own direction in step with the language, without a reload. */
const DirectionSync = ({ dir }: Readonly<{ dir: "ltr" | "rtl" }>) => {
  const { setDirection } = useDirection();
  useEffect(() => { setDirection(dir); }, [dir, setDirection]);
  return null;
};
