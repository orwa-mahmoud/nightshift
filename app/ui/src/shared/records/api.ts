import type { CommandOutput, ReceiptCommands, ReceiptDocument, RunDetail } from "@contracts/runs";
import { COMMAND_OUTPUT_PORTION, RUN_PATHS } from "@contracts/runs";
import { QUERY_KEYS } from "@core/constants";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { queryOptions, useInfiniteQuery, useQuery } from "@tanstack/react-query";

/** One run with its records: its receipts, evidence, logs and the rest, for every screen that reads them. */
export const runQuery = (projectId: string, runId: string) =>
  queryOptions({ queryKey: QUERY_KEYS.run(projectId, runId), queryFn: ({ signal }) => getJson<RunDetail>(fillPath(RUN_PATHS.run, { projectId, runId }), signal) });

/** One file of a run's receipts folder: an item's receipt, the morning page, or another of the shift's pages. */
export const useReceipt = (projectId: string, runId: string, receiptId: string | null) =>
  useQuery({
    queryKey: QUERY_KEYS.receipt(projectId, runId, receiptId ?? ""),
    queryFn: ({ signal }) => getJson<ReceiptDocument>(fillPath(RUN_PATHS.receipt, { projectId, runId, receiptId: receiptId ?? "" }), signal),
    enabled: receiptId !== null,
  });

/** The commands observed for the item a receipt belongs to. */
export const useReceiptCommands = (projectId: string, runId: string, receiptId: string) =>
  useQuery({
    queryKey: QUERY_KEYS.receiptCommands(projectId, runId, receiptId),
    queryFn: ({ signal }) => getJson<ReceiptCommands>(fillPath(RUN_PATHS.receiptCommands, { projectId, runId, receiptId }), signal),
  });

/** One command's output, a portion at a time: the next portion is fetched only when asked for. */
export const useCommandOutput = (projectId: string, runId: string, callId: string) =>
  useInfiniteQuery({
    queryKey: QUERY_KEYS.commandOutput(projectId, runId, callId),
    initialPageParam: 0,
    queryFn: ({ pageParam }) =>
      getJson<CommandOutput>(`${fillPath(RUN_PATHS.commandOutput, { projectId, runId, callId })}?offset=${String(pageParam)}&limit=${String(COMMAND_OUTPUT_PORTION)}`),
    getNextPageParam: (last) => {
      const end = last.offset + last.text.length;
      return last.available && last.text.length > 0 && end < last.total ? end : undefined;
    },
  });
