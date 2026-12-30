import type { SequencePreview as Sequence } from "@contracts/board";
import type { PlanItem } from "@contracts/plans";
import { ITEM_STATES, PLAN_LACKS } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { ActionIcon, Group, List, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { StateView } from "@shared/ui/StateView";
import { IconArrowDown, IconArrowUp } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { numberedTitle } from "@shared/items/item-title";
import { BoardProblem } from "./BoardProblem";
import { itemKey } from "./target";
import type { BoardChanger } from "./use-board";
import { InlineText } from "@shared/markdown/InlineText";
import { usePendingCall } from "@shared/hooks/use-pending-call";
import { plainWords } from "@shared/markdown/parse";

/**
 * The plan's open items in the order they are written, each moved by hand one place at a time. A
 * move changes only the item's place: what waits for it still does, and the proposed order above
 * flags what the new place leaves unmet.
 */
const WrittenOrder = ({ items, planRevision, change }: Readonly<{ items: readonly PlanItem[]; planRevision: string; change: BoardChanger }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const move = usePendingCall("board.moveItem");
  const open = items.filter((item) => item.state === ITEM_STATES.open);
  if (open.length === 0) return null;
  /** One move at a time: each is made from the order the one before it left. */
  const to = (itemId: string, place: number) => { if (!move.pending) void move.run(() => change({ op: "moveItem", itemId, to: place, planRevision })); };
  return (
    <Stack gap={4} data-testid="board-written-order">
      <Text size="xs" c="dimmed">{t("board.sequence.written")}</Text>
      {open.map((item, place) => (
        <Group key={itemKey(item)} gap="xs" wrap="nowrap" data-testid="board-written-item" data-item={itemKey(item)}>
          <ActionIcon size="sm" variant="subtle" aria-label={t("board.sequence.earlier", { title: plainWords(item.title) })} disabled={place === 0} onClick={() => { to(itemKey(item), place - 1); }}>
            <IconArrowUp size={14} />
          </ActionIcon>
          <ActionIcon size="sm" variant="subtle" aria-label={t("board.sequence.later", { title: plainWords(item.title) })} disabled={place === open.length - 1} onClick={() => { to(itemKey(item), place + 1); }}>
            <IconArrowDown size={14} />
          </ActionIcon>
          <Text size="sm" dir="auto" style={{ overflowWrap: "anywhere" }}><InlineText text={numberedTitle(item)} /></Text>
        </Group>
      ))}
      <BoardProblem error={move.error} />
    </Stack>
  );
};

/** The order the plan's open items would run in, each with the items it waits for, and the ones that wait on one another in a circle, on one written later or on one the plan does not have. Nothing here rewrites an item. */
export const SequencePreview = ({ sequence, items, planRevision, change }: Readonly<{ sequence: Sequence; items: readonly PlanItem[]; planRevision: string | null; change: BoardChanger }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  return (
    <Stack gap="xs" data-testid="board-sequence">
      {sequence.order.length === 0 ? (
        <StateView state={{ kind: "empty", message: t("board.sequence.none") }} />
      ) : (
        <List listStyleType="none" size="sm" spacing={4}>
          {sequence.order.map((entry) => (
            <List.Item key={entry.itemId} data-testid="board-sequence-item" data-item={entry.itemId}>
              <Group gap="xs" wrap="wrap">
                <Text size="sm" fw={600} dir="auto" style={{ overflowWrap: "anywhere" }}><InlineText text={numberedTitle(entry)} /></Text>
                {entry.after.length > 0 && <Text size="xs" c="dimmed">{t("board.sequence.waitsFor", { items: format.names(entry.after) })}</Text>}
              </Group>
            </List.Item>
          ))}
        </List>
      )}
      {sequence.cycles.map((cycle) => (
        <Text key={cycle.join("|")} size="sm" c="red" data-testid="board-sequence-problem" data-flag="cycle">
          {t("board.sequence.cycle", { items: leftToRight([...cycle, cycle[0] ?? ""].join(" → ")) })}
        </Text>
      ))}
      {sequence.unmet.map((entry) => (
        <Text key={`${String(entry.item)}-${String(entry.waitsFor)}`} size="sm" c="red" data-testid="board-sequence-problem" data-flag="unmet">
          {t(`lacks.${entry.later ? PLAN_LACKS.later : PLAN_LACKS.missing}`, { item: entry.item, other: entry.waitsFor })}
        </Text>
      ))}
      {planRevision !== null && <WrittenOrder items={items} planRevision={planRevision} change={change} />}
    </Stack>
  );
};
