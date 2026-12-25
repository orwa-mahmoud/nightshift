import type { Draft } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useTranslation } from "react-i18next";
import { DRAFT_ACTIONS } from "./DraftActions";
import { LeaveDialog } from "./LeaveDialog";
import { useWhileShown } from "@shared/hooks/use-while-shown";

/** Drops one draft or several together, with the reason the person gives; the files stay, and each can come back. */
export const DropDialog = ({ projectId, drafts, onClose, onDone }: Readonly<{ projectId: string; drafts: readonly Draft[]; onClose: () => void; onDone: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const closeThis = useWhileShown(onClose);
  const dropping = useActionClick(DRAFT_ACTIONS.dropMany, () => {
    onDone();
    closeThis();
  });
  return (
    <LeaveDialog
      title={drafts.length === 1 ? t("drop.title") : t("drop.titleMany", { number: drafts.length })}
      about={t(drafts.length === 1 ? "drop.keeps" : "drop.keepsMany")}
      confirm={t("actions.drop")}
      drafts={drafts}
      leaving={dropping}
      onConfirm={(reason) => { dropping.send({ projectId, draftIds: drafts.map((draft) => draft.id), reason }); }}
      onClose={onClose}
    />
  );
};
