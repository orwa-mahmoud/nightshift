import type { PlanItem, PlanRoles, ReviewSeat, Seat, WorkSuggestion } from "@contracts/plans";
import { useSeatName } from "@shared/agents/use-seat-name";
import { NAMESPACES } from "@core/constants";
import { classNames } from "@core/class-names";
import { ActionIcon, Badge, Button, Group, Menu, MultiSelect, Paper, Select, Spoiler, Stack, Text, Tooltip } from "@mantine/core";
import { IconArrowDown, IconArrowUp, IconDots, IconPencil, IconTrash } from "@tabler/icons-react";
import { useActionClick } from "@shared/catalog/use-action-click";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { useClick } from "@shared/catalog/use-click";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { choiceOfSeat, seatOfChoice } from "./api";
import { ITEM_STATE_COLOURS } from "@shared/records/PlanView";
import { Blocks } from "@shared/markdown/Blocks";
import { LabelBadges } from "@shared/labels/LabelBadges";
import { useLabels } from "@shared/labels/use-labels";
import { recordLinks } from "@shared/records/paths";
import { parseBlocks } from "@shared/markdown/parse";
import { InlineText } from "@shared/markdown/InlineText";

import { ItemEditor, type ItemPart } from "./ItemEditor";
import { ItemSuggestion } from "./ItemSuggestion";
import classes from "./plan-item.module.css";
import { PLAN_ACTIONS } from "./PlanActions";
import { Saved } from "./Saved";
import { useFresh } from "./use-fresh";

/** The value a picker holds for "no review". */
export const NO_REVIEW = "none";

/** A review seat in words: "No review", or the seat as `words` names it; null when none is named. */
const reviewText = (review: ReviewSeat | null, noReview: string, words: (seat: Seat) => string): string | null => {
  if (review === null) return null;
  return review === "none" ? noReview : words(review);
};

/** What a role left empty on an item falls back to: the plan's own line for it, else the project's default. */
const useInherited = (roles: PlanRoles, nameOf: (seat: Seat) => string) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const fromPlan = (text: string | null) => (text === null ? t("inherit") : t("fromPlan", { seat: text }));
  return {
    worker: fromPlan(roles.builder === null ? null : nameOf(roles.builder)),
    review: fromPlan(reviewText(roles.review, t("reviewNone"), nameOf)),
    fallback: fromPlan(roles.fallback.length === 0 ? null : roles.fallback.map(nameOf).join(t("then"))),
  };
};

/** Who works an item, each role as the item names it, else as the plan does, else the project's default. */
const useWhoWorks = (item: PlanItem, roles: PlanRoles, nameOf: (seat: Seat) => string) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const review = item.review ?? roles.review;
  const fallback = item.fallback.length > 0 ? item.fallback : roles.fallback;
  const worker = item.builder ?? roles.builder;
  return [
    { label: t("worker"), value: worker === null ? t("inherit") : nameOf(worker) },
    { label: t("review"), value: reviewText(review, t("reviewNone"), nameOf) ?? t("inherit") },
    { label: t("fallback"), value: fallback.length === 0 ? t("inherit") : fallback.map(nameOf).join(t("then")) },
  ];
};

/** A long item folds to its first lines, so the plan can be read down. */
const BODY_FOLD = 150;

/**
 * One item: what it says, and who builds it, reviews it and takes over. The roles read as one line;
 * changing them opens the pickers, and Save keeps them together.
 */
export const PlanItemCard = ({ projectId, planKey, planPath, item, count, picked, roles, choices, reviewChoices, suggestion }: Readonly<{ projectId: string; planKey: string; planPath: string | null; item: PlanItem; count: number; /** The part a click elsewhere asked to open, with a number that grows with each ask. */ picked: { readonly part: ItemPart | "roles"; readonly ask: number } | null; roles: PlanRoles; choices: { value: string; label: string }[]; reviewChoices: { value: string; label: string }[]; /** What an agent suggested for it; null for nothing. */ suggestion: WorkSuggestion | null }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const labels = useLabels(projectId);
  const nameOf = useSeatName(projectId);
  const inherited = useInherited(roles, nameOf);
  const whoWorks = useWhoWorks(item, roles, nameOf);
  const inheritsAll = whoWorks.every((role) => role.value === t("inherit"));
  const { t: tRuns } = useTranslation(NAMESPACES.runs);
  const { t: tCommon } = useTranslation();
  const { call, error, done } = useClick();
  const blocks = useMemo(() => parseBlocks(item.body), [item.body]);
  const links = useMemo(() => recordLinks(projectId, planPath), [projectId, planPath]);
  const [changing, setChanging] = useState(false);
  const [editing, setEditing] = useState<ItemPart | "title" | null>(null);
  const [removing, setRemoving] = useState(false);
  const moving = useActionClick(PLAN_ACTIONS.move);
  const taking = useActionClick(PLAN_ACTIONS.remove);
  const card = useRef<HTMLDivElement>(null);
  const fresh = useFresh(item.revision);
  useEffect(() => {
    if (picked === null) return;
    card.current?.scrollIntoView({ block: "center" });
    if (picked.part === "roles") setChanging(true);
    else setEditing(picked.part);
  }, [picked?.ask]);
  const saved = {
    worker: choiceOfSeat(item.builder),
    review: item.review === "none" ? NO_REVIEW : choiceOfSeat(item.review),
    fallback: item.fallback.map((seat) => choiceOfSeat(seat) ?? "").filter((value) => value !== ""),
  };
  const [worker, setWorker] = useState<string | null>(saved.worker);
  const [review, setReview] = useState<string | null>(saved.review);
  const [fallback, setFallback] = useState<string[]>(saved.fallback);
  const changed = worker !== saved.worker || review !== saved.review || fallback.join(";") !== saved.fallback.join(";");
  const named = { projectId, planKey, item: item.id ?? item.number };
  const move = (place: number) => { moving.send({ ...named, place }); };
  const moveProblem = moving.problem ?? taking.problem;
  const cancel = () => {
    setWorker(saved.worker);
    setReview(saved.review);
    setFallback(saved.fallback);
    setChanging(false);
  };
  return (
    <Paper p="md" radius="lg" ref={card} className={classNames(surfaces.solid, fresh ? classes.fresh : "")} data-testid="plan-item" data-item={item.id ?? ""} data-number={item.number}>
      <Stack gap="sm">
        <Group justify="space-between" wrap="nowrap" align="flex-start">
          <Text fw={600} style={{ overflowWrap: "anywhere" }}>
            <InlineText text={item.title} />
          </Text>
          <Group gap={4} wrap="nowrap" style={{ flex: "none" }}>
            <Badge variant="light" color={ITEM_STATE_COLOURS[item.state]}>
              {tRuns(`item.${item.state}`)}
            </Badge>
            <Tooltip label={t("edit.item")}>
              <ActionIcon variant="subtle" size="sm" aria-label={`${t("edit.item")}: ${item.title}`} onClick={() => { setEditing("title"); }}>
                <IconPencil size={14} />
              </ActionIcon>
            </Tooltip>
            <Menu position="bottom-end" withinPortal>
              <Menu.Target>
                <ActionIcon variant="subtle" size="sm" aria-label={t("edit.more", { title: item.title })}>
                  <IconDots size={14} />
                </ActionIcon>
              </Menu.Target>
              <Menu.Dropdown>
                <Menu.Item leftSection={<IconArrowUp size={14} />} disabled={item.number === 1} onClick={() => { move(item.number - 1); }}>{t("edit.up")}</Menu.Item>
                <Menu.Item leftSection={<IconArrowDown size={14} />} disabled={item.number === count} onClick={() => { move(item.number + 1); }}>{t("edit.down")}</Menu.Item>
                <Menu.Item leftSection={<IconTrash size={14} />} color="red" onClick={() => { setRemoving(true); }}>{t("edit.remove")}</Menu.Item>
              </Menu.Dropdown>
            </Menu>
          </Group>
        </Group>
        <ConfirmDialog opened={removing} title={t("edit.removeTitle")} body={item.title} action={t("edit.remove")} onClose={() => { setRemoving(false); }} onConfirm={() => { taking.send({ ...named, revision: item.revision }); }} />
        {moveProblem !== null && <StateView state={{ kind: "failed", message: moveProblem }} />}
        {editing !== null && <ItemEditor projectId={projectId} planKey={planKey} item={item} focus={editing} onClose={() => { setEditing(null); }} />}
        <LabelBadges labels={labels} priority={item.priority} tags={[]} />
        {editing === null && blocks.length > 0 && (
          <Spoiler maxHeight={BODY_FOLD} showLabel={tCommon("longText.more")} hideLabel={tCommon("longText.less")}>
            <Text component="div" size="sm" data-testid="plan-item-body">
              <Blocks blocks={blocks} context={links} />
            </Text>
          </Spoiler>
        )}
        {suggestion !== null && <ItemSuggestion projectId={projectId} planKey={planKey} suggestion={suggestion} />}
        <Group justify="space-between" align="center" wrap="nowrap" gap="sm">
          <Group gap="lg" data-testid="plan-item-roles">
            {/* An item that names nobody says so once. */}
            {inheritsAll && (
              <Text size="xs" c="dimmed">
                {t("inheritAll")}
              </Text>
            )}
            {!inheritsAll && whoWorks.map((role) => (
              <Text key={role.label} size="xs">
                <Text span size="xs" c="dimmed">
                  {role.label}:
                </Text>{" "}
                {role.value}
              </Text>
            ))}
          </Group>
          {!changing && (
            <Button size="compact-xs" variant="subtle" style={{ flex: "none" }} onClick={() => { setChanging(true); }}>
              {t("changeRoles")}
            </Button>
          )}
        </Group>
        {changing && (
          <Stack gap="xs">
            <Group grow align="flex-end">
              <Select label={t("worker")} placeholder={inherited.worker} data={choices} value={worker} onChange={setWorker} clearable searchable />
              <Select label={t("review")} placeholder={inherited.review} data={[{ value: NO_REVIEW, label: t("reviewNone") }, ...reviewChoices]} value={review} onChange={setReview} clearable searchable />
              <MultiSelect label={t("fallback")} placeholder={fallback.length === 0 ? inherited.fallback : undefined} data={choices} value={fallback} onChange={setFallback} searchable />
            </Group>
            <Group gap="xs" justify="flex-end">
              <Button size="xs" variant="default" onClick={cancel}>
                {tCommon("actions.cancel")}
              </Button>
              <Button
                size="xs"
                disabled={!changed}
                onClick={() => {
                  call(
                    PLAN_ACTIONS.assign,
                    {
                      ...named,
                      builder: worker ?? "",
                      review: review ?? "",
                      fallback: fallback.join(";"),
                    },
                    () => { setChanging(false); },
                  );
                }}
              >
                {tCommon("actions.save")}
              </Button>
            </Group>
          </Stack>
        )}
        {/* A model the person turned off, or one its agent no longer lists, is said where it is still chosen. */}
        {[worker, review === NO_REVIEW ? null : review, ...fallback].map((value, index) => (value === null ? null : <ModelFlag key={`${String(index)}-${value}`} seat={seatOfChoice(value)} />))}
        <Saved shown={done} />
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      </Stack>
    </Paper>
  );
};
