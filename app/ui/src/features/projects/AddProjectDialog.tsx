import { ERROR_CODES } from "@contracts/api";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import type { ProjectSummary } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { reportUnexplained, useFailureText } from "@shared/api/failure";
import { clickCall, useCatalog } from "@shared/catalog/context";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";
import { FolderDialog } from "@shared/folders/FolderDialog";
import { useState } from "react";
import { useTranslation } from "react-i18next";

/** Picks a folder and adds it to the person's projects through the catalog. */
export const AddProjectDialog = ({ opened, onClose, onAdded }: Readonly<{ opened: boolean; onClose: () => void; onAdded: (project: ProjectSummary) => void }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const { t: tCommon } = useTranslation();
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const failure = useFailureText();
  const [error, setError] = useState<string | null>(null);

  const add = (folder: string) => {
    setError(null);
    catalog.execute(clickCall("project.add", { path: folder })).then(
      (receipt) => {
        if (receipt.status !== RECEIPT_STATUSES.executed) {
          setError(receipt.code === ERROR_CODES.invalidRequest ? tCommon("folders.unreadable") : problemOf(receipt));
          return;
        }
        const project = (receipt.result as { project?: ProjectSummary } | undefined)?.project;
        if (project !== undefined) onAdded(project);
        onClose();
      },
      (cause: unknown) => {
        reportUnexplained(cause, "project.add");
        setError(failure(cause));
      },
    );
  };

  return <FolderDialog opened={opened} title={t("add.title")} error={error} onClose={onClose} onPick={add} />;
};
