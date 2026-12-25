import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import type { PlanItem, WorkSuggestion } from "@contracts/plans";
import { ITEM_STATES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { classNames } from "@core/class-names";
import { REMOVES } from "@core/theme";
import { ActionIcon, Badge, Group, Menu, Paper, Spoiler, Stack, Text, Tooltip } from "@mantine/core";
import { OnwardArrow } from "@shared/ui/reading-arrows";
import { IconArrowDown, IconArrowUp, IconCopy, IconDots, IconPencil, IconTrash } from "@tabler/icons-react";
import { useActionClick } from "@shared/catalog/use-action-click";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import { memo, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ITEM_STATE_COLOURS } from "@shared/records/PlanView";
import { Blocks } from "@shared/markdown/Blocks";
import { LabelBadges } from "@shared/labels/LabelBadges";
import { useLabels } from "@shared/labels/use-labels";
import { recordLinks } from "@shared/records/paths";
import { parseBlocks, plainWords } from "@shared/markdown/parse";
import { InlineText } from "@shared/markdown/InlineText";

import { ItemEditor, type ItemPart, type ItemWords } from "./ItemEditor";
import { ItemToPlan } from "./ManagePlan";
import { ItemSuggestion } from "./ItemSuggestion";
import { usePlanInHand } from "./assignments/context";
import { ItemAgents } from "./assignments/ItemAgents";
import { ItemRepositories, unknownRepositories } from "./assignments/ItemRepositories";
import classes from "./plan-item.module.css";
import { PLAN_ACTIONS } from "./action-keys";
import { numberedTitle } from "./item-title";
import { useFresh } from "./use-fresh";

/** A long item folds to its first lines, so the plan can be read down. */
const BODY_FOLD = 150;

/**
 * One item: what it says, who builds it, reviews it and takes over, and the repositories it works in
 * when the project has several. Who works it reads at a glance and is changed on demand.
 */
export const PlanItemCard = memo(function PlanItemCard({ item, picked, suggestion, onLost }: Readonly<{ item: PlanItem; /** The part a click elsewhere asked to open, with a number that grows with each ask. */ picked: { readonly part: ItemPart | "roles" | "repositories"; readonly ask: number } | null; /** What an agent suggested for it; null for nothing. */ suggestion: WorkSuggestion | null; /** Takes what was being written in it when someone else took it out of the plan. */ onLost: (words: ItemWords) => void }>) {
  const { projectId, plan } = usePlanInHand();
  const planKey = plan.key;
  const count = plan.items.length;
  const { t } = useTranslation(NAMESPACES.plans);
  const labels = useLabels(projectId);
  const { t: tShifts } = useTranslation(NAMESPACES.shifts);
  const { t: tCommon } = useTranslation();
  const blocks = useMemo(() => parseBlocks(item.body), [item.body]);
  const links = useMemo(() => recordLinks(projectId, plan.path), [projectId, plan.path]);
  const [editing, setEditing] = useState<ItemPart | "title" | null>(null);
  const [removing, setRemoving] = useState(false);
  /** The item on its way to another plan. */
  const [sending, setSending] = useState<"move" | "copy" | null>(null);
  const moving = useActionClick(PLAN_ACTIONS.move);
  const taking = useActionClick(PLAN_ACTIONS.remove);
  const card = useRef<HTMLDivElement>(null);
  const editButton = useOpenerFocus(editing !== null);
  const fresh = useFresh(item.revision);
  useEffect(() => {
    if (picked === null) return;
    card.current?.scrollIntoView({ block: "center" });
    if (picked.part !== "roles" && picked.part !== "repositories") setEditing(picked.part);
  }, [picked?.ask]);
  const named = { projectId, planKey, item: item.id ?? item.number };
  const move = (place: number) => { moving.send({ ...named, place }); };
  const moveProblem = moving.problem ?? taking.problem;
  return (
    <Paper p="md" radius="lg" ref={card} className={classNames(surfaces.solid, fresh ? classes.fresh : "")} data-testid="plan-item" data-item={item.id ?? ""} data-number={item.number}>
      <Stack gap="sm">
        <Group justify="space-between" wrap="nowrap" align="flex-start">
          <Text fw={600} style={{ overflowWrap: "anywhere" }}>
            <InlineText text={numberedTitle(item)} />
          </Text>
          <Group gap={4} wrap="nowrap" style={{ flex: "none" }}>
            {/* A plan's items are to be done; only one that is not says so. */}
            {item.state !== ITEM_STATES.open && (
              <Badge variant="light" color={ITEM_STATE_COLOURS[item.state]}>
                {tShifts(`item.${item.state}`)}
              </Badge>
            )}
            <Tooltip label={t("edit.item")}>
              <ActionIcon ref={editButton} variant="subtle" size="sm" aria-label={`${t("edit.item")}: ${plainWords(item.title)}`} onClick={() => { setEditing("title"); }}>
                <IconPencil size={14} />
              </ActionIcon>
            </Tooltip>
            <Menu position="bottom-end" withinPortal>
              <Menu.Target>
                <ActionIcon variant="subtle" size="sm" aria-label={t("edit.more", { title: plainWords(item.title) })}>
                  <IconDots size={14} />
                </ActionIcon>
              </Menu.Target>
              <Menu.Dropdown>
                <Menu.Item leftSection={<IconArrowUp size={14} />} disabled={item.number === 1} onClick={() => { move(item.number - 1); }}>{t("edit.up")}</Menu.Item>
                <Menu.Item leftSection={<IconArrowDown size={14} />} disabled={item.number === count} onClick={() => { move(item.number + 1); }}>{t("edit.down")}</Menu.Item>
                <Menu.Item leftSection={<OnwardArrow size={14} />} onClick={() => { setSending("move"); }}>{t("manage.item.move")}</Menu.Item>
                <Menu.Item leftSection={<IconCopy size={14} />} onClick={() => { setSending("copy"); }}>{t("manage.item.copy")}</Menu.Item>
                <Menu.Item leftSection={<IconTrash size={14} />} color={REMOVES} onClick={() => { setRemoving(true); }}>{t("edit.remove")}</Menu.Item>
              </Menu.Dropdown>
            </Menu>
          </Group>
        </Group>
        <ConfirmDialog opened={removing} title={t("edit.removeTitle")} body={plainWords(item.title)} action={t("edit.remove")} onClose={() => { setRemoving(false); }} onConfirm={() => { taking.send({ ...named, revision: item.revision }); }} />
        {sending !== null && <ItemToPlan projectId={projectId} planKey={planKey} item={item} copy={sending === "copy"} onClose={() => { setSending(null); }} />}
        {moveProblem !== null && <StateView state={{ kind: "failed", message: moveProblem }} />}
        {editing !== null && <ItemEditor projectId={projectId} planKey={planKey} item={item} fields={plan.itemFields} focus={editing} onLost={taking.sent === undefined ? onLost : undefined} onClose={() => { setEditing(null); }} />}
        <LabelBadges labels={labels} priority={item.priority} tags={[]} />
        {editing === null && blocks.length > 0 && (
          <Spoiler maxHeight={BODY_FOLD} showLabel={tCommon("longText.more")} hideLabel={tCommon("longText.less")}>
            <Text component="div" size="sm" data-testid="plan-item-body">
              <Blocks blocks={blocks} context={links} />
            </Text>
          </Spoiler>
        )}
        {suggestion !== null && <ItemSuggestion projectId={projectId} planKey={planKey} suggestion={suggestion} />}
        <ItemAgents item={item} openAsk={picked?.part === "roles" ? picked.ask : undefined} />
        {(plan.repositories.length > 1 || unknownRepositories(plan, item).length > 0) && <ItemRepositories item={item} openAsk={picked?.part === "repositories" ? picked.ask : undefined} />}
      </Stack>
    </Paper>
  );
});
