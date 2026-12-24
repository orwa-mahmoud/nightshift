import type { Draft, LabelsResponse } from "@contracts/drafts";
import type { ItemClosing } from "@contracts/punch-list";
import { CloseDialog } from "./CloseDialog";
import { DraftEditor } from "./DraftEditor";
import { DropDialog } from "./DropDialog";
import { ToPlanDialog } from "./ToPlanDialog";

/** What is open over the list: a draft being written or changed, or drafts on their way to a plan, out of the list or to the shift they came from. */
export type Over =
  | { readonly kind: "edit"; readonly draft: Draft | null }
  | { readonly kind: "plan"; readonly drafts: readonly Draft[] }
  | { readonly kind: "drop"; readonly drafts: readonly Draft[] }
  | { readonly kind: "close"; readonly draft: Draft; readonly closing: ItemClosing };

interface DraftDialogsProps {
  readonly projectId: string;
  readonly over: Over | null;
  readonly drafts: readonly Draft[];
  readonly labels: LabelsResponse;
  readonly onClose: () => void;
  readonly onLeft: (to: "planned" | "dropped", drafts: readonly Draft[]) => void;
  readonly onClosed: (draft: Draft) => void;
}

/** The dialog that is open over the drafts, when one is. */
export const DraftDialogs = ({ projectId, over, drafts, labels, onClose, onLeft, onClosed }: DraftDialogsProps) => {
  switch (over?.kind) {
    case "edit":
      return <DraftEditor projectId={projectId} draft={over.draft} drafts={drafts} labels={labels} onClose={onClose} />;
    case "plan":
      return <ToPlanDialog projectId={projectId} chosen={over.drafts} drafts={drafts} onClose={onClose} onDone={() => { onLeft("planned", over.drafts); }} />;
    case "drop":
      return <DropDialog projectId={projectId} drafts={over.drafts} onClose={onClose} onDone={() => { onLeft("dropped", over.drafts); }} />;
    case "close":
      return <CloseDialog projectId={projectId} draft={over.draft} closing={over.closing} onClose={onClose} onDone={() => { onClosed(over.draft); }} />;
    default:
      return null;
  }
};
