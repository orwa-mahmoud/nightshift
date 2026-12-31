import type { ProjectHistory } from "@contracts/history";
import { API_PATHS } from "@contracts/api";
import type { CommandOutput, ReceiptCommands, ReceiptDocument, ShiftDetail, ShiftsResponse, ShiftSummary } from "@contracts/shifts";
import { COMMAND_OUTPUT_PORTION, SHIFT_PATHS } from "@contracts/shifts";
import { QUERY_KEYS } from "@core/constants";
import { characterCount } from "@core/cut-text";
import { SECOND_MS } from "@core/time";
import { getJson, getText } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { isStopping } from "@shared/shifts/standing";
import { recordFilePath } from "./paths";
import { queryOptions, useInfiniteQuery, useQuery } from "@tanstack/react-query";

/** How often a shift that is stopping is read again: a command that ends writes no record. */
const STOPPING_EVERY_MS = 3 * SECOND_MS;

const whileStopping = (shifts: readonly ShiftSummary[]): number | false => (shifts.some(isStopping) ? STOPPING_EVERY_MS : false);

/** A shift as it stands now. */
export const readShift = (projectId: string, shiftId: string, signal?: AbortSignal) => getJson<ShiftDetail>(fillPath(SHIFT_PATHS.shift, { projectId, shiftId }), signal);

/** One shift with its records: its receipts, evidence, logs and the rest, for every screen that reads them. */
export const shiftQuery = (projectId: string, shiftId: string) =>
  queryOptions({ queryKey: QUERY_KEYS.shift(projectId, shiftId), queryFn: ({ signal }) => readShift(projectId, shiftId, signal), refetchInterval: ({ state }) => whileStopping(state.data === undefined ? [] : [state.data]) });

/** One file of a shift's receipts folder: an item's receipt, the morning page, or another of the shift's pages. */
export const useReceipt = (projectId: string, shiftId: string, receiptId: string | null) =>
  useQuery({
    queryKey: QUERY_KEYS.receipt(projectId, shiftId, receiptId ?? ""),
    queryFn: ({ signal }) => getJson<ReceiptDocument>(fillPath(SHIFT_PATHS.receipt, { projectId, shiftId, receiptId: receiptId ?? "" }), signal),
    enabled: receiptId !== null,
  });

/** A Markdown record as the file it is. */
export const useRecordFile = (projectId: string, path: string) =>
  useQuery({ queryKey: QUERY_KEYS.recordFile(projectId, path), queryFn: ({ signal }) => getText(recordFilePath(projectId, path), signal) });

/** The commands observed for the item a receipt belongs to. */
export const useReceiptCommands = (projectId: string, shiftId: string, receiptId: string) =>
  useQuery({
    queryKey: QUERY_KEYS.receiptCommands(projectId, shiftId, receiptId),
    queryFn: ({ signal }) => getJson<ReceiptCommands>(fillPath(SHIFT_PATHS.receiptCommands, { projectId, shiftId, receiptId }), signal),
  });

/** One command's output, a portion at a time: the next portion is fetched only when asked for. */
export const useCommandOutput = (projectId: string, shiftId: string, callId: string) =>
  useInfiniteQuery({
    queryKey: QUERY_KEYS.commandOutput(projectId, shiftId, callId),
    initialPageParam: 0,
    queryFn: ({ pageParam }) =>
      getJson<CommandOutput>(`${fillPath(SHIFT_PATHS.commandOutput, { projectId, shiftId, callId })}?offset=${String(pageParam)}&limit=${String(COMMAND_OUTPUT_PORTION)}`),
    getNextPageParam: (last) => {
      const end = last.offset + characterCount(last.text);
      return last.available && last.text.length > 0 && end < last.total ? end : undefined;
    },
  });

/** A project's history: its index entries, what each condensed shift delivered, its subjects and its usage. */
export const useProjectHistory = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.history(projectId), queryFn: ({ signal }) => getJson<ProjectHistory>(fillPath(API_PATHS.projectHistory, { projectId }), signal) });

/** Every shift of a project. */
export const shiftsQuery = (projectId: string) =>
  queryOptions({ queryKey: QUERY_KEYS.shifts(projectId), queryFn: ({ signal }) => getJson<ShiftsResponse>(fillPath(SHIFT_PATHS.shifts, { projectId }), signal), refetchInterval: ({ state }) => whileStopping(state.data?.shifts ?? []) });
