import type { Plan, PlanItem } from "@contracts/plans";
import { ITEM_STATES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Checkbox, List, Stack, Text, TextInput } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { InlineText } from "@shared/markdown/InlineText";
import { PlanPicker } from "@shared/plans/PlanPicker";
import { useNameTaken } from "@shared/plans/use-plans";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { PageAction } from "@shared/ui/PageActions";
import { StateView } from "@shared/ui/StateView";
import { IconCopy, IconPencil, IconTrash } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "./action-keys";
import { useWhileShown } from "@shared/hooks/use-while-shown";

/** The plan's new name, or the name of its copy. */
const NameDialog = ({ projectId, plan, op, onClose }: Readonly<{ projectId: string; plan: Plan; op: "rename" | "duplicate"; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [name, setName] = useState(op === "rename" ? plan.name : t("manage.copyOf", { name: plan.name }));
  const naming = useActionClick(op === "rename" ? PLAN_ACTIONS.rename : PLAN_ACTIONS.duplicate, useWhileShown(onClose));
  const wanted = name.trim();
  // The plan may keep its own name; its copy may not take it.
  const taken = useNameTaken(projectId, wanted, op === "rename" ? plan.key : undefined) && !naming.underway;
  const isSame = op === "rename" && wanted === plan.name;
  return (
    <Dialog opened onClose={onClose} title={t(`manage.${op}.title`)}>
      <form onSubmit={(event) => { event.preventDefault(); if (!taken) naming.send({ projectId, planKey: plan.key, name: wanted }); }}>
        <Stack gap="md" data-testid={`${op}-plan`}>
          <Text size="sm" c="dimmed">{t(`manage.${op}.about`)}</Text>
          <TextInput label={t("manage.name")} value={name} onChange={(event) => { setName(event.currentTarget.value); }} error={taken ? t("pick.taken") : undefined} required dir="auto" data-autofocus />
          <DialogFooter note={naming.problem !== null && <StateView state={{ kind: "failed", message: naming.problem }} />}>
            <Button type="submit" loading={naming.pending} disabled={wanted === "" || isSame || taken}>{t(`manage.${op}.label`)}</Button>
          </DialogFooter>
        </Stack>
      </form>
    </Dialog>
  );
};

/** Deletes the plan after naming its open items, which become drafts unless the person says otherwise. */
export const DeleteDialog = ({ projectId, plan, onClose }: Readonly<{ projectId: string; plan: Plan; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const open = plan.items.filter((item) => item.state === ITEM_STATES.open);
  const [keep, setKeep] = useState(true);
  const deleting = useActionClick(PLAN_ACTIONS.delete, useWhileShown(onClose));
  return (
    <Dialog opened onClose={onClose} title={t("manage.delete.title", { name: plan.name })}>
      <Stack gap="md" data-testid="delete-plan">
        <Text size="sm">{t("manage.delete.about")}</Text>
        {open.length > 0 && (
          <>
            <Text size="sm" fw={600}>{t("manage.delete.open", { number: open.length })}</Text>
            <List size="sm" mah={220} style={{ overflow: "auto" }}>
              {open.map((item) => <List.Item key={item.id ?? item.number}><InlineText text={item.title} /></List.Item>)}
            </List>
            <Checkbox label={t("manage.delete.keep")} checked={keep} onChange={(event) => { setKeep(event.currentTarget.checked); }} />
          </>
        )}
        <DialogFooter note={deleting.problem !== null && <StateView state={{ kind: "failed", message: deleting.problem }} />}>
          <Button variant="default" disabled={deleting.pending} onClick={onClose}>{tCommon("actions.cancel")}</Button>
          <Button color="red" loading={deleting.pending} onClick={() => { deleting.send({ projectId, planKey: plan.key, keepItems: open.length > 0 && keep }); }}>{t("manage.delete.label")}</Button>
        </DialogFooter>
      </Stack>
    </Dialog>
  );
};

/** What can be done with the plan whole, from its page's menu. */
export const ManagePlan = ({ projectId, plan }: Readonly<{ projectId: string; plan: Plan }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [open, setOpen] = useState<"rename" | "duplicate" | "delete" | null>(null);
  const close = () => { setOpen(null); };
  return (
    <>
      <PageAction label={t("manage.rename.label")} icon={<IconPencil size={16} />} onClick={() => { setOpen("rename"); }} />
      <PageAction label={t("manage.duplicate.label")} icon={<IconCopy size={16} />} onClick={() => { setOpen("duplicate"); }} />
      <PageAction label={t("manage.delete.label")} icon={<IconTrash size={16} />} onClick={() => { setOpen("delete"); }} />
      {(open === "rename" || open === "duplicate") && <NameDialog projectId={projectId} plan={plan} op={open} onClose={close} />}
      {open === "delete" && <DeleteDialog projectId={projectId} plan={plan} onClose={close} />}
    </>
  );
};

/** Moves or copies an item into another plan, waiting or new. */
export const ItemToPlan = ({ projectId, planKey, item, copy, onClose }: Readonly<{ projectId: string; planKey: string; item: PlanItem; copy: boolean; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [to, setTo] = useState("");
  const sending = useActionClick(PLAN_ACTIONS.itemToPlan, useWhileShown(onClose));
  return (
    <Dialog opened onClose={onClose} title={t(copy ? "manage.item.copy" : "manage.item.move")}>
      <form onSubmit={(event) => { event.preventDefault(); if (to.trim() !== "") sending.send({ projectId, planKey, item: item.id ?? item.number, to: to.trim(), newPlan: true, copy }); }}>
        <Stack gap="md" data-testid="item-to-plan">
          <Text size="sm" fw={600}><InlineText text={item.title} /></Text>
          <PlanPicker projectId={projectId} label={t("manage.item.plan")} value={to} onChange={setTo} except={planKey} />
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
