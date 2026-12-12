import { useMemo } from "react";
import { useTranslation } from "react-i18next";

/** Names a language tag in the app's language, such as "Arabic (Saudi Arabia)" for `ar-SA`; a tag the browser cannot name stays as it is. */
export const useLanguageName = (): ((tag: string) => string) => {
  const { i18n } = useTranslation();
  return useMemo(() => {
    const names = new Intl.DisplayNames([i18n.language], { type: "language" });
    return (tag: string) => {
      try {
        return names.of(tag) ?? tag;
      } catch (cause) {
        if (cause instanceof RangeError) return tag;
        throw cause;
      }
    };
  }, [i18n.language]);
};
