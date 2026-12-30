import type { ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Button, Group } from "@mantine/core";
import { ItemEditor } from "@shared/items/ItemEditor";
import { IconPlus } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { canChangeList, isToDo, shiftList } from "./item-changes";

/** Adds an item to a shift that runs or is paused, last or before one that is still to be done. */
export const AddItem = ({ projectId, shift }: Readonly<{ projectId: string; shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [open, setOpen] = useState(false);
  if (!canChangeList(shift)) return null;
  return (
    <Group>
      <Button size="xs" variant="light" leftSection={<IconPlus size={14} />} onClick={() => { setOpen(true); }}>{t("edit.add")}</Button>
      {open && <ItemEditor list={shiftList(projectId, shift.id)} item={null} fields={shift.itemFields ?? []} before={shift.items.filter(isToDo)} window={t("edit.add")} onClose={() => { setOpen(false); }} />}
    </Group>
  );
};
