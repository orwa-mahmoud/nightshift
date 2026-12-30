import { NAMESPACES } from "@core/constants";
import { Button, Stack, Text } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useWhileShown } from "@shared/hooks/use-while-shown";
import { InlineText } from "@shared/markdown/InlineText";
import { PlanPicker } from "@shared/plans/PlanPicker";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { StateView } from "@shared/ui/StateView";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";

/** Moves or copies an item of a list into a plan, waiting or new, by the catalog action `actionKey` with `on` naming the item. */
export const ItemToPlan = ({ projectId, actionKey, on, title, except, copy = false, note, onClose }: Readonly<{
  projectId: string;
  actionKey: string;
  on: Readonly<Record<string, unknown>>;
  title: string;
  /** The key of the plan it leaves, which is not offered. */
  except?: string;
  copy?: boolean;
  /** What else happens with the move. */
  note?: ReactNode;
  onClose: () => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [to, setTo] = useState("");
  const sending = useActionClick(actionKey, useWhileShown(onClose));
  return (
    <Dialog opened onClose={onClose} title={t(copy ? "manage.item.copy" : "manage.item.move")}>
      <form onSubmit={(event) => { event.preventDefault(); if (to.trim() !== "") sending.send({ projectId, ...on, to: to.trim(), newPlan: true }); }}>
        <Stack gap="md" data-testid="item-to-plan">
          <Text size="sm" fw={600}><InlineText text={title} /></Text>
          {note}
          <PlanPicker projectId={projectId} label={t("manage.item.plan")} value={to} onChange={setTo} {...(except === undefined ? {} : { except })} />
          <DialogFooter note={sending.problem !== null && <StateView state={{ kind: "failed", message: sending.problem }} />}>
            <Button type="submit" loading={sending.pending} disabled={to.trim() === ""}>
              {t(copy ? "manage.item.doCopy" : "manage.item.doMove")}
            </Button>
          </DialogFooter>
        </Stack>
      </form>
    </Dialog>
  );
};
