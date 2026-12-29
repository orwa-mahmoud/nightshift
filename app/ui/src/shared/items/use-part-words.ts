import { useCatalogEntries } from "@shared/catalogs/CatalogPicks";
import type { CatalogName } from "@shared/catalogs/words";
import type { ItemDraft, SidePart } from "./draft";
import { useBudgetWords } from "./use-budget-words";

export const EVIDENCE_CATALOG: CatalogName = "evidence";
export const RECEIPTS_CATALOG: CatalogName = "receipts";

/** What each part beside what to build says, in one line to read. */
export const usePartWords = (projectId: string): ((draft: ItemDraft, part: SidePart) => string) => {
  const kinds = useCatalogEntries(projectId, EVIDENCE_CATALOG);
  const receipts = useCatalogEntries(projectId, RECEIPTS_CATALOG);
  const budgetWords = useBudgetWords();
  return (draft, part) => {
    switch (part) {
      case "evidence":
        return [...draft.evidence.kinds.map(kinds.titleOf), ...(draft.evidence.words === "" ? [] : [draft.evidence.words])].join(" · ");
      case "budget":
        return budgetWords(draft.budget);
      case "receipt":
        return receipts.titleOf(draft.receipt);
      default:
        return draft[part];
    }
  };
};
