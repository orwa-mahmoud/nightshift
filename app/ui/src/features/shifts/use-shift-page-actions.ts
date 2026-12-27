import type { ReceiptDocument, ShiftDiffResponse } from "@contracts/shifts";
import { SHIFT_PATHS } from "@contracts/shifts";
import { ACTION_KINDS } from "@contracts/catalog";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { enumOf, optionalWholeNumberArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { readableMarkdown } from "@shared/ui/readable-markdown";
import { useNavigate } from "react-router";
import { readComputerUse } from "./api";
import { SECTIONS, type ShiftSection } from "./shift-sections";

/** How much of a patch an agent reads back from shift.diff at a time when it names no length, so a large change does not flood its context; it reads on from `next`. */
const AGENT_PATCH_CHARS = 20_000;

interface ShiftPageParts {
  readonly projectId: string;
  readonly shiftId: string;
  readonly floorPath: string;
  /** Whether the shift has been read. */
  readonly isRead: boolean;
  /** The sections this shift has. */
  readonly sections: readonly ShiftSection[];
  readonly show: (section: ShiftSection) => void;
  readonly receiptIds: readonly string[];
  readonly openReceipt: (receiptId: string) => void;
  readonly hasComputer: boolean;
}

/** What an agent can show of the open shift: its Floor, each section, a receipt, its changes and its use of the computer. */
export const useShiftPageActions = ({ projectId, shiftId, floorPath, isRead, sections, show, receiptIds, openReceipt, hasComputer }: ShiftPageParts): void => {
  const navigate = useNavigate();

  useAction(
    () => ({
      descriptor: {
        key: "shift.floor",
        kind: ACTION_KINDS.navigate,
        description: "Show the open shift on the 3D floor, where its night replays from its timeline.",
        arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      },
      run: async () => navigate(floorPath),
    }),
    [floorPath, navigate],
  );

  useAction(
    () => ({
      descriptor: {
        key: "shift.tab",
        kind: ACTION_KINDS.navigate,
        description: "Show one part of the open shift's page, such as its items, timeline, decisions, receipts, evidence, findings or shift log.",
        arguments: {
          type: "object",
          properties: { tab: { type: "string", enum: [...sections], description: "The part to show; log is the shift log." } },
          required: ["tab"],
          additionalProperties: false,
        },
      },
      isAvailable: () => isRead,
      run: (args) => { show(args.tab as ShiftSection); },
    }),
    [isRead, sections, show],
  );

  useAction(
    () => ({
      descriptor: {
        key: "shift.receipt",
        kind: ACTION_KINDS.navigate,
        description: "Open one of the open shift's receipts: what was done for an item, how it was checked, and what is still open.",
        arguments: {
          type: "object",
          properties: { receiptId: { type: "string", enum: enumOf(receiptIds), description: "The receipt." } },
          required: ["receiptId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => receiptIds.length > 0,
      run: async (args) => {
        const id = String(args.receiptId);
        openReceipt(id);
        // The agent reads what the person now sees.
        const receipt = await getJson<ReceiptDocument>(fillPath(SHIFT_PATHS.receipt, { projectId, shiftId, receiptId: id }));
        return { id, text: readableMarkdown(receipt.markdown) };
      },
    }),
    [receiptIds.join("|"), projectId, shiftId],
  );

  useAction(
    () => ({
      descriptor: {
        key: "shift.diff",
        kind: ACTION_KINDS.navigate,
        description: `Show what the open shift changed on its branch since it started. The patch comes a part at a time, ${String(AGENT_PATCH_CHARS)} characters unless length says otherwise; read on from the answer's next.`,
        arguments: {
          type: "object",
          properties: {
            from: { type: "number", minimum: 0, description: "Where in the patch to start, in characters; 0 when left out." },
            length: { type: "number", minimum: 1, description: `How many characters of the patch to return; ${String(AGENT_PATCH_CHARS)} when left out.` },
          },
          required: [],
          additionalProperties: false,
        },
      },
      isAvailable: () => isRead,
      run: async (args) => {
        show(SECTIONS.changes);
        const read = await getJson<ShiftDiffResponse>(fillPath(SHIFT_PATHS.diff, { projectId, shiftId }));
        if (read.diff === null) return { problem: read.problem };
        const from = optionalWholeNumberArgument(args, "from") ?? 0;
        const length = optionalWholeNumberArgument(args, "length") ?? AGENT_PATCH_CHARS;
        const end = from + length;
        const { patch } = read.diff;
        // The agent reads the patch a part at a time; the person sees all of it on the page.
        return { branch: read.diff.branch, base: read.diff.base, stat: read.diff.stat, patch: patch.slice(from, end), from, next: end < patch.length ? end : null, total: patch.length };
      },
    }),
    [isRead, projectId, shiftId],
  );

  useAction(
    () => ({
      descriptor: {
        key: "shift.computer-use",
        kind: ACTION_KINDS.navigate,
        description: "Show what the open shift uses of the computer: memory and disk in bytes, processor as cores in use, and agents at work, now and at their highest. A figure that could not be read is null.",
        arguments: {
          type: "object",
          properties: { samples: { type: "boolean", description: "Whether to return every figure recorded over the shift too, each with its time in epoch milliseconds; no when left out." } },
          required: [],
          additionalProperties: false,
        },
      },
      isAvailable: () => hasComputer,
      run: async (args) => {
        show(SECTIONS.computer);
        const use = await readComputerUse(projectId, shiftId);
        if (use === null) throw new Error("this core does not record what a shift uses of the computer; update Nightshift");
        const { samples, ...figures } = use;
        return args.samples === true ? { ...figures, samples } : figures;
      },
    }),
    [hasComputer, projectId, shiftId],
  );
};
