import type { ShiftDetail, ShiftItem } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { REMOVES } from "@core/theme";
import { ActionIcon, Box, Menu, Stack, Text } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useFormat } from "@shared/format";
import { editableOf } from "@shared/items/draft";
import { ItemEditor } from "@shared/items/ItemEditor";
import { ItemToPlan } from "@shared/items/ItemToPlan";
import { plainWords } from "@shared/markdown/parse";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { OnwardArrow } from "@shared/ui/reading-arrows";
import { StateView } from "@shared/ui/StateView";
import { IconArrowDown, IconArrowUp, IconDots, IconNotes, IconPencil, IconTrash } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { AtWork } from "./at-work";
import { useWorkerName } from "./floor/FloorGlance";
import { COORDINATOR } from "./floor/replay";
import { canChangeList, holdersOf, isToDo, SHIFT_ITEM_ACTIONS, shiftList } from "./item-changes";

/** What the menu of an item asks before it does it. */
type Asked = "edit" | "remove" | "draft" | "plan";

/** Who works on the item now, and what happens to them: an agent is taken off it first, and the Coordinator goes on with the list as it then is. */
const TakenOff = ({ holders }: Readonly<{ holders: AtWork["agents"] }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const workerName = useWorkerName();
  const format = useFormat();
  const others = holders.filter(({ role }) => role !== COORDINATOR);
  return (
    <>
      {others.length > 0 && <Text size="sm" c="orange" data-testid="taken-off">{t("itemMenu.takesOff", { names: format.names(others.map(workerName)) })}</Text>}
      {others.length < holders.length && <Text size="sm" c="orange" data-testid="goes-on">{t("itemMenu.goesOn")}</Text>}
    </>
  );
};

/**
 * What the owner can do with an item of a shift that runs or is paused, behind three dots: edit it,
 * move it in the order, send it to a draft or a plan, or remove it. Nothing for an item that is done,
 * or on a shift that is over. Its own presses never open the item under it.
 */
export const ItemMenu = ({ projectId, shift, item, work, onEdit }: Readonly<{ projectId: string; shift: ShiftDetail; item: ShiftItem; work: AtWork; /** Edits it where it stands; left out, its form opens in a window. */ onEdit?: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  const workerName = useWorkerName();
  const format = useFormat();
  const [asked, setAsked] = useState<Asked | null>(null);
  const moving = useActionClick(SHIFT_ITEM_ACTIONS.move);
  const removing = useActionClick(SHIFT_ITEM_ACTIONS.remove);
  const sending = useActionClick(SHIFT_ITEM_ACTIONS.send);
  const editable = editableOf(item);
  if (editable === null || !canChangeList(shift) || !isToDo(item)) return null;
  const on = { projectId, shiftId: shift.id, item: item.id };
  const holders = holdersOf(work, item.id);
  const takeOff = holders.length === 0 ? {} : { takeOff: true };
  const title = plainWords(item.title);
  const nextTo = (place: number) => shift.items.find((other) => other.number === place);
  const canStandAt = (place: number): boolean => {
    const other = nextTo(place);
    return other !== undefined && isToDo(other);
  };
  const move = (place: number) => { moving.send({ ...on, place }); };
  const close = () => { setAsked(null); };
  const toDraft = () => { sending.send({ ...on, ...takeOff, draft: true }); };
  const problem = moving.problem ?? removing.problem ?? sending.problem;
  const busy = moving.pending || removing.pending || sending.pending;
  return (
    <Box style={{ flex: "none" }} onClick={(event) => { event.stopPropagation(); }}>
      <Menu position="bottom-end" withinPortal>
        <Menu.Target>
          <ActionIcon variant="subtle" color="gray" size="sm" loading={busy} aria-label={tPlans("edit.more", { title })} data-testid="item-menu">
            <IconDots size={16} />
          </ActionIcon>
        </Menu.Target>
        <Menu.Dropdown>
          {holders.length > 0 && <Menu.Label>{t("itemMenu.atWork", { names: format.names(holders.map(workerName)) })}</Menu.Label>}
          <Menu.Item leftSection={<IconPencil size={14} />} onClick={() => { if (onEdit === undefined) setAsked("edit"); else onEdit(); }}>{tPlans("edit.item")}</Menu.Item>
          <Menu.Item leftSection={<IconArrowUp size={14} />} disabled={!canStandAt(item.number - 1)} onClick={() => { move(item.number - 1); }}>{tPlans("edit.up")}</Menu.Item>
          <Menu.Item leftSection={<IconArrowDown size={14} />} disabled={!canStandAt(item.number + 1)} onClick={() => { move(item.number + 1); }}>{tPlans("edit.down")}</Menu.Item>
          <Menu.Item leftSection={<IconNotes size={14} />} onClick={() => { if (holders.length === 0) toDraft(); else setAsked("draft"); }}>{t("itemMenu.toDraft")}</Menu.Item>
          <Menu.Item leftSection={<OnwardArrow size={14} />} onClick={() => { setAsked("plan"); }}>{t("itemMenu.toPlan")}</Menu.Item>
          <Menu.Divider />
          <Menu.Item leftSection={<IconTrash size={14} />} color={REMOVES} onClick={() => { setAsked("remove"); }}>{tPlans("edit.remove")}</Menu.Item>
        </Menu.Dropdown>
      </Menu>
      {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
      {asked === "edit" && <ItemEditor list={shiftList(projectId, shift.id)} item={editable} fields={shift.itemFields ?? []} window={tPlans("edit.item")} onClose={close} />}
      {asked === "plan" && <ItemToPlan projectId={projectId} actionKey={SHIFT_ITEM_ACTIONS.send} on={{ ...on, ...takeOff }} title={item.title} note={<TakenOff holders={holders} />} onClose={close} />}
      <ConfirmDialog
        opened={asked === "remove" || asked === "draft"}
        title={asked === "draft" ? t("itemMenu.toDraft") : tPlans("edit.removeTitle")}
        body={<Stack gap="xs"><Text size="sm">{title}</Text><TakenOff holders={holders} /></Stack>}
        action={asked === "draft" ? t("itemMenu.doDraft") : tPlans("edit.remove")}
        onClose={close}
        onConfirm={() => { if (asked === "draft") toDraft(); else removing.send({ ...on, ...takeOff, revision: item.revision }); }}
      />
    </Box>
  );
};
