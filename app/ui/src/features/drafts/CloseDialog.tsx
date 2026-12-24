import type { Draft } from "@contracts/drafts";
import type { ItemClosing } from "@contracts/punch-list";
import { NAMESPACES } from "@core/constants";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useTranslation } from "react-i18next";
import { DRAFT_ACTIONS } from "./DraftActions";
import { LeaveDialog } from "./LeaveDialog";
import { useWhileShown } from "@shared/hooks/use-while-shown";

/** Closes a draft on the archived shift it came from, as done already or not needed; it moves there and does not come back. */
export const CloseDialog = ({ projectId, draft, closing, onClose, onDone }: Readonly<{ projectId: string; draft: Draft; closing: ItemClosing; onClose: () => void; onDone: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const { t: tShifts } = useTranslation(NAMESPACES.shifts);
  const closeThis = useWhileShown(onClose);
  const sending = useActionClick(DRAFT_ACTIONS.move, () => {
    onDone();
    closeThis();
  });
  const word = tShifts(`closings.${closing}`);
  return (
    <LeaveDialog
      title={t("close.title", { word })}
      about={t("close.about", { word })}
      confirm={word}
      drafts={[draft]}
      leaving={sending}
      onConfirm={(reason) => { sending.send({ projectId, draftId: draft.id, move: closing, reason }); }}
      onClose={onClose}
    />
  );
};
