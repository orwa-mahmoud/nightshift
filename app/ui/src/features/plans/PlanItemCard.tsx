import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import type { PlanItem, PlanLack, WorkSuggestion } from "@contracts/plans";
import { ITEM_STATES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { classNames } from "@core/class-names";
import { REMOVES } from "@core/theme";
import { ActionIcon, Badge, Group, Menu, Paper, Spoiler, Stack, Text, Tooltip } from "@mantine/core";
import { OnwardArrow } from "@shared/ui/reading-arrows";
import { IconArrowDown, IconArrowsExchange, IconArrowUp, IconChecklist, IconCopy, IconDots, IconFileText, IconHourglass, IconPencil, IconTrash, IconTrophy, IconUserCheck } from "@tabler/icons-react";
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
import { recordFileUrl, recordLinks } from "@shared/records/paths";
import { useRecordFileClick } from "@shared/records/RecordFileLink";
import { parseBlocks, plainWords } from "@shared/markdown/parse";
import { readableMarkdown } from "@shared/ui/readable-markdown";
import { InlineText } from "@shared/markdown/InlineText";
import { useFormat } from "@shared/format";

import { draftOf, isSet, type ItemDraft, type ItemPart, SIDE_PARTS, type SidePart } from "@shared/items/draft";
import { ItemEditor } from "@shared/items/ItemEditor";
import { AddParts, ItemLine } from "@shared/items/ItemLine";
import { PART_ICONS } from "@shared/items/part-looks";
import { usePartWords } from "@shared/items/use-part-words";
import parts from "@shared/items/item-parts.module.css";
import { ItemToPlan } from "@shared/items/ItemToPlan";
import { ItemSuggestion } from "./ItemSuggestion";
import { ItemLacks } from "./PlanLacks";
import { usePlanInHand } from "./assignments/context";
import { AGENT_PARTS, type AgentPart, ItemAgents, standInsOf } from "./assignments/ItemAgents";
import { Beside } from "@shared/team/Agents";
import { FIRST_CANDIDATES, useCompete } from "./assignments/use-compete";
import { reviewersOf } from "@shared/team/lines";
import { AssignedAgents, assignedInAll } from "./assignments/AssignedAgents";
import { ItemRepositories, unknownRepositories } from "./assignments/ItemRepositories";
import landed from "@shared/ui/fresh.module.css";
import { PLAN_ACTIONS, planList } from "./action-keys";
import { numberedTitle } from "@shared/items/item-title";
import { useFresh } from "@shared/hooks/use-fresh";

/** A long item folds to its first lines, so the plan can be read down. */
const BODY_FOLD = 150;

/** What a part says on its line: Markdown where it is written as such. */
const PartSays = ({ text, markdown }: Readonly<{ text: string; markdown: boolean }>) => (
  <Text component="div" size="sm" lineClamp={3} dir="auto">
    {markdown ? <Blocks blocks={parseBlocks(text)} /> : <InlineText text={text} />}
  </Text>
);

/** What a click on a card opens: a part of what the item says, who works it, or its repositories. */
export type CardPart = ItemPart | AgentPart | "repositories";
/** What stands open on a card: one of its parts, the whole item, or nothing. */
type OpenPart = CardPart | "item" | null;
const AGENT_LINES: ReadonlySet<OpenPart> = new Set(Object.values(AGENT_PARTS));
const isAgentPart = (part: OpenPart): part is AgentPart => AGENT_LINES.has(part);

/**
 * One item: what to build, then a line for each thing it says beside that, who works it among them,
 * and a button for each thing it could still be given. Every line opens where it stands, one at a time.
 */
export const PlanItemCard = memo(function PlanItemCard({ item, picked, suggestion, waitsFor, lacks, onLost, onGates }: Readonly<{ item: PlanItem; /** The part a click elsewhere asked to open, with a number that grows with each ask. */ picked: { readonly part: CardPart; readonly ask: number } | null; /** What an agent suggested for it; null for nothing. */ suggestion: WorkSuggestion | null; /** The items it waits for, by number. */ waitsFor: readonly number[]; /** What the plan is said to lack about it. */ lacks: readonly PlanLack[]; /** Takes what was being written in it when someone else took it out of the plan. */ onLost: (words: ItemDraft) => void; /** Opens the gates, which hold for every item. */ onGates: () => void }>) {
  const { projectId, plan } = usePlanInHand();
  const planKey = plan.key;
  const list = planList(projectId, planKey);
  const count = plan.items.length;
  const { t } = useTranslation(NAMESPACES.plans);
  const labels = useLabels(projectId);
  const { t: tShifts } = useTranslation(NAMESPACES.shifts);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const openFile = useRecordFileClick();
  /** Those of the plan, before it: one that is missing or comes later is said as a warning. */
  const waits = waitsFor.filter((number) => !lacks.some((lack) => lack.waitsFor === number));
  const said = draftOf(item);
  const partWords = usePartWords(projectId);
  const competing = useCompete(item);
  const labelling = useActionClick(PLAN_ACTIONS.change);
  const blocks = useMemo(() => parseBlocks(item.what ?? ""), [item.what]);
  const links = useMemo(() => recordLinks(projectId, plan.path), [projectId, plan.path]);
  const [editing, setEditing] = useState<OpenPart>(null);
  const [removing, setRemoving] = useState(false);
  /** The item on its way to another plan. */
  const [sending, setSending] = useState<"move" | "copy" | null>(null);
  const moving = useActionClick(PLAN_ACTIONS.move);
  const taking = useActionClick(PLAN_ACTIONS.remove);
  const card = useRef<HTMLDivElement>(null);
  const isWhole = editing === "item" || editing === "what";
  const editButton = useOpenerFocus(isWhole);
  const fresh = useFresh(item.revision);
  useEffect(() => {
    if (picked === null) return;
    card.current?.scrollIntoView({ block: "center" });
    setEditing(picked.part);
  }, [picked?.ask]);
  const named = { projectId, planKey, item: item.id ?? item.number };
  const move = (place: number) => { moving.send({ ...named, place }); };
  const problem = moving.problem ?? taking.problem ?? labelling.problem;
  const isOpen = item.state === ITEM_STATES.open;
  const about = plainWords(item.title);
  const lost = taking.sent === undefined ? onLost : undefined;
  const close = () => { setEditing(null); };
  const toggle = (part: CardPart) => (opened: boolean) => { setEditing(opened ? part : null); };
  const isUnreadBudget = item.limits !== null && "unread" in item.limits;
  const holds = (part: SidePart) => isSet(said, part) || (part === "budget" && isUnreadBudget);
  const hasRepositories = plan.repositories.length > 1 || unknownRepositories(plan, item).length > 0;
  /** What the item can still be given: the parts it does not have, a second look at it, a stand-in, and Builders that compete. */
  const toAdd = [
    ...SIDE_PARTS.filter((part) => !holds(part) && editing !== part).map((part) => ({ part, icon: PART_ICONS[part], label: t(`edit.${part}`), onAdd: () => { setEditing(part); } })),
    ...(reviewersOf(plan, item.number).length > 0 || editing === AGENT_PARTS.reviewers ? [] : [{ part: AGENT_PARTS.reviewers, icon: IconUserCheck, label: t("agents.places.reviewer"), onAdd: () => { setEditing(AGENT_PARTS.reviewers); } }]),
    ...(standInsOf(item, plan.roles.fallback).length > 0 || editing === AGENT_PARTS.fallback ? [] : [{ part: AGENT_PARTS.fallback, icon: IconArrowsExchange, label: t("fallback"), onAdd: () => { setEditing(AGENT_PARTS.fallback); } }]),
    ...(item.competition !== null || !isOpen ? [] : [{ part: "competition", icon: IconTrophy, label: t("competition.compared"), pending: competing.pending, onAdd: () => { competing.change({ count: FIRST_CANDIDATES }); setEditing(AGENT_PARTS.builder); } }]),
  ];
  return (
    <Paper p="md" radius="lg" ref={card} className={classNames(surfaces.solid, fresh ? landed.fresh : "")} data-testid="plan-item" data-item={item.id ?? ""} data-number={item.number}>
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
              <ActionIcon ref={editButton} variant="subtle" size="sm" aria-label={`${t("edit.item")}: ${plainWords(item.title)}`} onClick={() => { setEditing("item"); }}>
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
                {item.path != null && (
                  <Menu.Item component="a" href={recordFileUrl(projectId, item.path)} target="_blank" rel="noreferrer" leftSection={<IconFileText size={14} />} onClick={openFile({ projectId, path: item.path })}>
                    {tCommon("record.openFile")}
                  </Menu.Item>
                )}
                <Menu.Item leftSection={<IconTrash size={14} />} color={REMOVES} onClick={() => { setRemoving(true); }}>{t("edit.remove")}</Menu.Item>
              </Menu.Dropdown>
            </Menu>
          </Group>
        </Group>
        <ConfirmDialog opened={removing} title={t("edit.removeTitle")} body={plainWords(item.title)} action={t("edit.remove")} onClose={() => { setRemoving(false); }} onConfirm={() => { taking.send({ ...named, revision: item.revision }); }} />
        {sending !== null && <ItemToPlan projectId={projectId} actionKey={PLAN_ACTIONS.itemToPlan} on={{ planKey, item: item.id ?? item.number, copy: sending === "copy" }} title={item.title} except={planKey} copy={sending === "copy"} onClose={() => { setSending(null); }} />}
        {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
        <Group gap="md">
          <LabelBadges labels={labels} priority={item.priority} tags={[]} onPriority={(priority) => { labelling.send({ ...named, priority }); }} />
          {/* One agent is named on its line; several are counted by role first. */}
          {isOpen && assignedInAll(item.assigned) > 1 && <AssignedAgents assigned={item.assigned} />}
        </Group>
        <ItemLacks lacks={lacks} />
        {isWhole && <ItemEditor list={list} item={item} fields={plan.itemFields} onLost={lost} onClose={close} />}
        {!isWhole && blocks.length > 0 && (
          <Spoiler maxHeight={BODY_FOLD} showLabel={tCommon("longText.more")} hideLabel={tCommon("longText.less")}>
            <Text component="div" size="sm" data-testid="plan-item-body">
              <Blocks blocks={blocks} context={links} />
            </Text>
          </Spoiler>
        )}
        {suggestion !== null && <ItemSuggestion projectId={projectId} planKey={planKey} suggestion={suggestion} />}
        <div className={parts.lines}>
          {waits.length > 0 && <ItemLine icon={IconHourglass} label={t("order.waiting.label")} about={about} part="waits" opened={false} says={<Text size="sm">{t("order.waiting.why", { items: format.names(waits) })}</Text>} />}
          {!isWhole && SIDE_PARTS.filter((part) => holds(part) || editing === part).map((part) => (
            <ItemLine key={part} icon={PART_ICONS[part]} label={t(`edit.${part}`)} about={about} part={part} opened={editing === part} onOpen={toggle(part)} says={part === "budget" && isUnreadBudget ? <Text size="sm" c="orange">{item.budget}</Text> : <PartSays text={partWords(said, part)} markdown={part === "verify"} />}>
              <ItemEditor list={list} item={item} fields={plan.itemFields} only={part} onLost={lost} onClose={close} />
            </ItemLine>
          ))}
          <ItemAgents item={item} opened={isAgentPart(editing) ? editing : null} onOpen={setEditing} problem={competing.problem} />
          {isOpen && plan.gatesText.text !== "" && (
            <ItemLine icon={IconChecklist} label={t("gates.label")} about={about} part="gates" opened={false} onOpen={onGates} says={<>{plan.gates.length > 0 ? <Text size="sm" lineClamp={2} ff="monospace" dir="ltr">{plan.gates.join(" · ")}</Text> : <Text size="sm" lineClamp={2} dir="auto">{plainWords(readableMarkdown(plan.gatesText.text))}</Text>}<Beside>{t("item.fromPlan")}</Beside></>} />
          )}
          {hasRepositories && <ItemRepositories item={item} opened={editing === "repositories"} onOpen={toggle("repositories")} />}
        </div>
        {!isWhole && <AddParts parts={toAdd} about={about} />}
      </Stack>
    </Paper>
  );
});
