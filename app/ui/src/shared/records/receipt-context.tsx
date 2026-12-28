import type { BlockContext } from "@shared/markdown/Blocks";
import { EvidenceImage } from "./EvidenceImage";
import { linkedPath, MARKDOWN_FILE, receiptImageUrl } from "./paths";
import { receiptRelative } from "./receipt-parts";

/** The folder a file is in. */
export const folderOf = (path: string): string => path.slice(0, Math.max(path.lastIndexOf("/"), 0));

/** Where a receipt's pictures and links come from: its run's files, its sibling receipts, or the record file a link names. */
export interface ReceiptPlace {
  readonly projectId: string;
  readonly shiftId: string;
  readonly folder: string;
  readonly receiptIds: ReadonlySet<string>;
  readonly onOpenReceipt: ((receiptId: string) => void) | undefined;
}

/** How a receipt's text draws its pictures and where its links lead: a sibling receipt opens in the view, another Markdown file of the shift opens as a file. */
export const receiptContext = ({ projectId, shiftId, folder, receiptIds, onOpenReceipt }: ReceiptPlace): BlockContext => ({
  softBreaks: true,
  image: (src, alt) => <EvidenceImage src={receiptImageUrl(projectId, shiftId, receiptRelative(src))} label={alt} fileName={receiptRelative(src)} />,
  link: (href) => {
    const path = receiptRelative(href);
    if (!MARKDOWN_FILE.test(path)) return null;
    const sibling = path.replace(MARKDOWN_FILE, "");
    if (onOpenReceipt !== undefined && receiptIds.has(sibling)) return { onClick: () => { onOpenReceipt(sibling); } };
    const named = linkedPath(`${folder}/`, path);
    return named === null ? null : { file: { projectId, path: named } };
  },
});
