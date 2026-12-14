import type { PlanItem, PlanRoles, ReviewSeat, Seat } from "@contracts/plans";
import { seatText } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, MultiSelect, Paper, Select, Stack, Text } from "@mantine/core";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { useClick } from "@shared/catalog/use-click";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { choiceOfSeat, seatOfChoice } from "./api";
import { ITEM_STATE_COLOURS, seatLabel } from "@shared/records/PlanView";
import { type BlockContext, Blocks } from "@shared/markdown/Blocks";
import { linkedPath, MARKDOWN_FILE, recordFileUrl } from "@shared/records/paths";
import { parseBlocks } from "@shared/markdown/parse";
import { InlineText } from "@shared/markdown/InlineText";

import { Saved } from "./Saved";

/** The value a picker holds for "no review". */
export const NO_REVIEW = "none";

/** A review seat in words: "No review", or the seat as `words` names it; null when none is named. */
const reviewText = (review: ReviewSeat | null, noReview: string, words: (seat: Seat) => string): string | null => {
  if (review === null) return null;
  return review === "none" ? noReview : words(review);
};

/** What a role left empty on an item falls back to: the plan's own line for it, else the project's default. */
const useInherited = (roles: PlanRoles) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const fromPlan = (text: string | null) => (text === null ? t("inherit") : t("fromPlan", { seat: text }));
  return {
    worker: fromPlan(roles.worker === null ? null : seatText(roles.worker)),
    review: fromPlan(reviewText(roles.review, t("reviewNone"), seatText)),
    fallback: fromPlan(roles.fallback.length === 0 ? null : roles.fallback.map(seatText).join(t("then"))),
  };
};

/** Who works an item, each role as the item names it, else as the plan does, else the project's default. */
const useWhoWorks = (item: PlanItem, roles: PlanRoles) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const review = item.review ?? roles.review;
  const fallback = item.fallback.length > 0 ? item.fallback : roles.fallback;
  const worker = item.worker ?? roles.worker;
  return [
    { label: t("worker"), value: worker === null ? t("inherit") : seatLabel(worker) },
    { label: t("review"), value: reviewText(review, t("reviewNone"), seatLabel) ?? t("inherit") },
    { label: t("fallback"), value: fallback.length === 0 ? t("inherit") : fallback.map(seatLabel).join(t("then")) },
  ];
};

/**
 * One item: what it says, and who builds it, reviews it and takes over. The roles read as one line;
 * changing them opens the pickers, and Save keeps them together.
 */
/** Where a link in a plan item leads: a Markdown record it names, read from the plan's own folder, opens as that file. */
const planLinks = (projectId: string, planPath: string | null): BlockContext => ({
  link: (href) => {
    if (planPath === null || !MARKDOWN_FILE.test(href)) return null;
    const path = linkedPath(planPath, href);
    return path === null ? null : { href: recordFileUrl(projectId, path) };
  },
});

export const PlanItemCard = ({ projectId, planPath, item, roles, choices, reviewChoices }: Readonly<{ projectId: string; planPath: string | null; item: PlanItem; roles: PlanRoles; choices: { value: string; label: string }[]; reviewChoices: { value: string; label: string }[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const inherited = useInherited(roles);
  const whoWorks = useWhoWorks(item, roles);
  const { t: tRuns } = useTranslation(NAMESPACES.runs);
  const { t: tCommon } = useTranslation();
  const { call, error, done } = useClick();
  const blocks = useMemo(() => parseBlocks(item.body), [item.body]);
  const links = useMemo(() => planLinks(projectId, planPath), [projectId, planPath]);
  const [changing, setChanging] = useState(false);
  const saved = {
    worker: choiceOfSeat(item.worker),
    review: item.review === "none" ? NO_REVIEW : choiceOfSeat(item.review),
    fallback: item.fallback.map((seat) => choiceOfSeat(seat) ?? "").filter((value) => value !== ""),
  };
  const [worker, setWorker] = useState<string | null>(saved.worker);
  const [review, setReview] = useState<string | null>(saved.review);
  const [fallback, setFallback] = useState<string[]>(saved.fallback);
  const changed = worker !== saved.worker || review !== saved.review || fallback.join(";") !== saved.fallback.join(";");
  const cancel = () => {
    setWorker(saved.worker);
    setReview(saved.review);
    setFallback(saved.fallback);
    setChanging(false);
  };
  return (
    <Paper p="md" radius="lg" className={surfaces.solid} data-testid="plan-item" data-item={item.id ?? ""} data-number={item.number}>
      <Stack gap="sm">
        <Group justify="space-between" wrap="nowrap" align="flex-start">
          <Text fw={600} style={{ overflowWrap: "anywhere" }}>
            <InlineText text={item.title} />
          </Text>
          <Badge variant="light" color={ITEM_STATE_COLOURS[item.state]} style={{ flex: "none" }}>
            {tRuns(`item.${item.state}`)}
          </Badge>
        </Group>
        {blocks.length > 0 && (
          <Text component="div" size="sm" data-testid="plan-item-body">
            <Blocks blocks={blocks} context={links} />
          </Text>
        )}
        <Group justify="space-between" align="center" wrap="nowrap" gap="sm">
          <Group gap="lg" data-testid="plan-item-roles">
            {whoWorks.map((role) => (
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
                    "plan.assign",
                    {
                      ...(item.id === null ? {} : { itemId: item.id }),
                      number: item.number,
                      worker: worker ?? "",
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
