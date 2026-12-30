import type { ToldEntry } from "@contracts/told";
import { NAMESPACES } from "@core/constants";
import { useTranslation } from "react-i18next";

/** What an entry is called: Nightshift's own parts by what they are, anything else by its name. */
export const useEntryName = (): ((entry: ToldEntry) => string) => {
  const { t } = useTranslation(NAMESPACES.told);
  return ({ part, name }) => (part === null ? name : t(`parts.${part}`));
};
