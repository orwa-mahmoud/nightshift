import { ACTION_KINDS } from "@contracts/catalog";
import { ITEM_STATES, type ShiftDetail, type ShiftItem } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Button, Stack, Text } from "@mantine/core";
import { enumOf, requiredTextArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { StateView } from "@shared/ui/StateView";
import { isPaused } from "@shared/shifts/standing";
import { IconArrowBackUp, IconCheck } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { markItemDone } from "./api";
import { refreshAfterArchiving } from "./ArchiveShift";

/** The catalog action that marks an item as already done, or takes the mark back. */
const MARK_KEY = "shift.item-done";

/** What the owner can say of an item of the shift: that it is done already, or that it is not after all; null for one they can say nothing of. A shift whose last item they marked is finished, and still takes the mark back. */
const sayable = (shift: ShiftDetail, item: ShiftItem): "mark" | "takeBack" | null => {
  if (item.ownerMarked) return shift.archive === null ? "takeBack" : null;
  return isPaused(shift) && item.state === ITEM_STATES.open && item.closing === null ? "mark" : null;
};

/** Whether the owner can say of any item of the shift that it is already done, or take that back. */
export const canMarkItems = (shift: ShiftDetail): boolean => shift.items.some((item) => sayable(shift, item) !== null);

/** The action behind the buttons that mark an item of the open shift, kept once by its page. */
export const useItemMarks = (projectId: string, shift: ShiftDetail | undefined): void => {
  const queryClient = useQueryClient();
  const ids = shift?.items.filter((item) => sayable(shift, item) !== null).map(({ id }) => id) ?? [];
  const shiftId = shift?.id ?? "";
  useAction(
    () => ({
      descriptor: {
        key: MARK_KEY,
        kind: ACTION_KINDS.write,
        description: "Mark an open item of the paused shift as already done by its owner, or take that mark back until the shift is archived.",
        on: { projectId, shiftId },
        arguments: {
          type: "object",
          properties: { itemId: { type: "string", enum: enumOf(ids), description: "The item." }, takeBack: { type: "boolean", description: "Whether the mark is taken back." } },
          required: ["itemId", "takeBack"],
          additionalProperties: false,
        },
      },
      personOnly: true,
      isAvailable: () => ids.length > 0,
      run: async (args) => {
        try {
          return await markItemDone(projectId, shiftId, requiredTextArgument(args, "itemId"), args.takeBack === true);
        } finally {
          refreshAfterArchiving(queryClient, projectId);
        }
      },
    }),
    [projectId, shiftId, ids.join("|"), queryClient],
  );
};

/** The button that marks an item of a paused shift as already done, or takes the owner's mark back. Nothing for any other item. */
export const ItemMark = ({ shift, item, explained = false }: Readonly<{ shift: ShiftDetail; item: ShiftItem; /** With a line that says what the mark means. */ explained?: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { call, busy, error } = useClick();
  const says = sayable(shift, item);
  if (says === null) return null;
  const takeBack = says === "takeBack";
  return (
    <Stack gap={6} align="flex-start" data-testid="item-mark">
      {explained && <Text size="sm" c="dimmed">{t(takeBack ? "itemMark.marked" : "itemMark.about")}</Text>}
      <Button
        size="xs"
        variant={takeBack ? "subtle" : "default"}
        leftSection={takeBack ? <IconArrowBackUp size={14} /> : <IconCheck size={14} />}
        loading={busy !== null}
        onClick={(event) => {
          event.stopPropagation();
          call(MARK_KEY, { itemId: item.id, takeBack });
        }}
      >
        {t(`itemMark.${says}`)}
      </Button>
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </Stack>
  );
};
