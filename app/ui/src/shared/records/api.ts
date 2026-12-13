import type { ReceiptDocument } from "@contracts/runs";
import { RUN_PATHS } from "@contracts/runs";
import { QUERY_KEYS } from "@core/constants";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useQuery } from "@tanstack/react-query";

/** One file of a run's receipts folder: an item's receipt, the morning page, or another of the shift's pages. */
export const useReceipt = (projectId: string, runId: string, receiptId: string | null) =>
  useQuery({
    queryKey: QUERY_KEYS.receipt(projectId, runId, receiptId ?? ""),
    queryFn: () => getJson<ReceiptDocument>(fillPath(RUN_PATHS.receipt, { projectId, runId, receiptId: receiptId ?? "" })),
    enabled: receiptId !== null,
  });
