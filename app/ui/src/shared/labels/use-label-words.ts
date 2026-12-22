import type { LabelsResponse } from "@contracts/drafts";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { errorCodeOf } from "../api/client";
import { labelsQuery } from "./use-labels";

/** What a list of a project's labels says when it shows none: they are read, could not be read, there is none yet, or none is called that. */
export const useLabelWords = (projectId: string): ((list: keyof LabelsResponse) => string) => {
  const { t } = useTranslation();
  const { data, error, isPending } = useQuery(labelsQuery(projectId));
  return (list) => {
    if (data !== undefined) return t(data[list].every((label) => label.hidden) ? "labels.noneYet" : "states.noMatch");
    return isPending ? t("states.loading") : t(`errors.${errorCodeOf(error)}`);
  };
};
