import type { SequencePreview as Sequence } from "@contracts/board";
import type { PlanItem } from "@contracts/plans";
import { ITEM_STATES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Badge, Group, List, Stack, Text } from "@mantine/core";
import { StateView } from "@shared/ui/StateView";
import { IconArrowDown, IconArrowUp } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";

import { BoardProblem } from "./BoardProblem";
import type { BoardChanger } from "./use-board";
import { InlineText } from "@shared/markdown/InlineText";
import { usePendingCall } from "@shared/hooks/use-pending-call";

/**
 * The plan's open items in the order they are written, each moved by hand one place at a time. A
 * move rewrites only the item's place through the plan write: its id, `After` lines, assignments
 * and links stay as written, and the proposed order above flags what the new place leaves unmet.
 */
const WrittenOrder = ({ items, planRevision, change }: Readonly<{ items: readonly PlanItem[]; planRevision: string; change: BoardChanger }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const move = usePendingCall("board.moveItem");
  const open = items.filter((item): item is PlanItem & { id: string } => item.state === ITEM_STATES.open && item.id !== null);
  const to = (itemId: string, place: number) => void move.run(() => change({ op: "moveItem", itemId, to: place, planRevision }));
  return (
    <Stack gap={4} data-testid="board-written-order">
      <Text size="xs" c="dimmed">{t("board.sequence.written")}</Text>
      {open.map((item, place) => (
        <Group key={item.id} gap="xs" wrap="nowrap" data-testid="board-written-item" data-item={item.id}>
          <ActionIcon size="sm" variant="subtle" aria-label={t("board.sequence.earlier", { title: item.title })} disabled={place === 0 || move.pending} onClick={() => { to(item.id, place - 1); }}>
            <IconArrowUp size={14} />
          </ActionIcon>
          <ActionIcon size="sm" variant="subtle" aria-label={t("board.sequence.later", { title: item.title })} disabled={place === open.length - 1 || move.pending} onClick={() => { to(item.id, place + 1); }}>
            <IconArrowDown size={14} />
          </ActionIcon>
          <Text size="sm"><InlineText text={item.title} /></Text>
          <Badge size="xs" variant="outline" color="gray">{item.id}</Badge>
        </Group>
      ))}
      <BoardProblem error={move.error} />
    </Stack>
  );
};

/** The order the plan's open items would run in, each with why, and the items that wait on one another in a circle or on one the plan does not have. Nothing here rewrites an item. */
export const SequencePreview = ({ sequence, items, planRevision, change }: Readonly<{ sequence: Sequence; items: readonly PlanItem[]; planRevision: string | null; change: BoardChanger }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <Stack gap="xs" data-testid="board-sequence">
      {sequence.order.length === 0 ? (
        <StateView state={{ kind: "empty", message: t("board.sequence.none") }} />
      ) : (
        <List type="ordered" size="sm" spacing={4}>
          {sequence.order.map((entry) => (
            <List.Item key={entry.itemId} data-testid="board-sequence-item" data-item={entry.itemId}>
              <Group gap="xs" wrap="wrap">
                <Text size="sm" fw={600}><InlineText text={entry.title} /></Text>
                <Badge size="xs" variant="outline" color="gray">{entry.itemId}</Badge>
                <Text size="xs" c="dimmed"><InlineText text={entry.reason} /></Text>
              </Group>
            </List.Item>
          ))}
        </List>
      )}
      {sequence.cycles.map((cycle) => (
        <Text key={cycle.join("|")} size="sm" c="red" data-testid="board-sequence-problem" data-flag="cycle">
          {t("board.sequence.cycle", { items: [...cycle, cycle[0] ?? ""].join(" → ") })}
        </Text>
      ))}
      {sequence.unmet.map((entry) => (
        <Text key={`${entry.itemId}-${entry.missing}`} size="sm" c="red" data-testid="board-sequence-problem" data-flag="unmet">
          {t("board.sequence.unmet", { item: entry.itemId, missing: entry.missing })}
        </Text>
      ))}
      {planRevision !== null && <WrittenOrder items={items} planRevision={planRevision} change={change} />}
    </Stack>
  );
};
