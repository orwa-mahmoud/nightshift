import { NAMESPACES } from "@core/constants";
import { useTranslation } from "react-i18next";

/** The name the records give a change nobody made through Nightshift. */
const HAND = "hand";

/** Who made a change of a shift's list, in words: a person or an agent by name, or a hand edit of the files. */
export const useChangedBy = () => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (who: string): string => (who === HAND ? t("later.byHand") : t("later.by", { who }));
};
