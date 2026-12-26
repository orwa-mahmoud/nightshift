import { useCallback } from "react";
import { useTranslation } from "react-i18next";

/** Who a record names: the person, and the computer they worked on. A core older than the screens names no computer. */
export interface Who {
  readonly by: string;
  readonly computer?: string;
}

/** The person with their computer, as every screen shows them, such as Ada (laptop); the person alone when it has no name. */
export const useWho = (): ((who: Who) => string) => {
  const { t } = useTranslation();
  return useCallback(({ by, computer = "" }: Who) => (by === "" || computer === "" ? by : t("personAt", { name: by, computer })), [t]);
};
