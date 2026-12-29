import type { PlanItem } from "@contracts/plans";
import { AGREEMENTS, PLAN_PLACES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Group, Text } from "@mantine/core";
import { plainWords } from "@shared/markdown/parse";
import { useLimitWords } from "@shared/records/use-limit-words";
import { StateView } from "@shared/ui/StateView";
import { IconArrowsExchange, IconHammer, IconTrophy, IconUserCheck } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { ItemLine } from "@shared/items/ItemLine";
import { AssignmentRow, AssignmentSummary } from "./AssignmentRow";
import { Competition } from "./Competition";
import { usePlanInHand } from "./context";
import { Fallbacks, numbered } from "./Fallbacks";
import type { LineRef } from "./lines";
import { reviewersOf, saidAt } from "./lines";
import { Reviewers } from "./Reviewers";
import { useAgentWords } from "./use-words";

/** The parts of who works on an item, each a line of its own. */
export const AGENT_PARTS = { builder: "builder", reviewers: "reviewers", fallback: "fallback" } as const;
export type AgentPart = (typeof AGENT_PARTS)[keyof typeof AGENT_PARTS];

/** The part whose line shows a place. */
export const agentPartOf = (place: LineRef["place"]): AgentPart => {
  if (place === PLAN_PLACES.reviewer) return AGENT_PARTS.reviewers;
  return place === PLAN_PLACES.fallback ? AGENT_PARTS.fallback : AGENT_PARTS.builder;
};

/** What a place says when its item is silent: the plan's line for it. */
const useSaid = () => {
  const { plan } = usePlanInHand();
  return (line: LineRef) => saidAt(plan, line) ?? ("item" in line && (line.place === PLAN_PLACES.reviewer || line.place === PLAN_PLACES.builder || line.place === PLAN_PLACES.fallback) ? saidAt(plan, { ...line, item: null }) : null);
};

/** Several agents one after another, each under its role once there is more than one. */
export const Agents = ({ lines, bare = false }: Readonly<{ lines: readonly LineRef[]; /** Their roles need no words where the line's own name says them. */ bare?: boolean }>) => {
  const { projectId } = usePlanInHand();
  const words = useAgentWords(projectId);
  const said = useSaid();
  return lines.map((line) => (
    <Group key={JSON.stringify(line)} gap={6} align="flex-start" data-place={line.place}>
      {!bare && lines.length > 1 && <Text size="xs" c="dimmed">{words.role(line, true)}:</Text>}
      <AssignmentSummary line={line} said={said(line)} />
    </Group>
  ));
};

/** What stands beside the agents of a line: how they agree, how long they go on, where they come from. */
export const Beside = ({ children }: Readonly<{ children: string }>) => <Text size="xs" c="dimmed">{children}</Text>;

/** Who builds an item: one Builder, or several that compete and who judges them. */
const BuilderLine = ({ item, opened, onOpen }: Readonly<{ item: PlanItem; opened: boolean; onOpen: (opened: boolean) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { plan } = usePlanInHand();
  const { competition, number } = item;
  const candidates = numbered(competition?.candidates ?? []).map(({ entry }) => ({ place: PLAN_PLACES.candidate, item: number, entry }) as const);
  const judges = numbered(competition?.judge.agents ?? []).map(({ entry }) => ({ place: PLAN_PLACES.judge, item: number, entry }) as const);
  const builder = { place: PLAN_PLACES.builder, item: number } as const;
  return (
    <ItemLine
      icon={competition === null ? IconHammer : IconTrophy}
      label={t(competition === null ? "agents.places.builder" : "competition.compared")}
      about={plainWords(item.title)}
      part={AGENT_PARTS.builder}
      opened={opened}
      onOpen={onOpen}
      says={competition === null ? (
        <>
          <Agents lines={[builder]} />
          {item.builder === null && plan.roles.builder !== null && <Beside>{t("item.fromPlan")}</Beside>}
        </>
      ) : (
        <>
          <Agents lines={[...candidates, ...judges]} />
          {competition.strategy !== null && <Beside>{t(`competition.strategy.${competition.strategy}.name`)}</Beside>}
          {competition.unworkable !== null && <Text size="sm" c="orange" role="status">{t(`competition.unworkable.${competition.unworkable.kind}`, { words: competition.unworkable.words ?? "" })}</Text>}
        </>
      )}
    >
      <Competition
        item={item}
        builder={
          <AssignmentRow line={builder} {...(competition === null ? { openAsk: 1 } : {})}>
            {competition !== null && <Text size="xs" c="dimmed">{t("competition.ownBuilder")}</Text>}
          </AssignmentRow>
        }
      />
    </ItemLine>
  );
};

/** Who reviews an item, how they agree and for how many rounds. */
const ReviewersLine = ({ item, opened, onOpen }: Readonly<{ item: PlanItem; opened: boolean; onOpen: (opened: boolean) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { plan } = usePlanInHand();
  const limitWords = useLimitWords();
  const all = numbered(reviewersOf(plan, item.number));
  const agreement = item.reviewing ?? plan.roles.reviewing ?? AGREEMENTS.coordinator;
  const rounds = limitWords(item.reviewRounds ?? plan.roles.reviewRounds);
  const lines = (all.length === 0 ? [{ entry: 1 }] : all).map(({ entry }) => ({ place: PLAN_PLACES.reviewer, item: item.number, entry }) as const);
  return (
    <ItemLine
      icon={IconUserCheck}
      label={t("reviewers.label")}
      about={plainWords(item.title)}
      part={AGENT_PARTS.reviewers}
      opened={opened}
      onOpen={onOpen}
      says={
        <>
          <Agents lines={lines} />
          {all.length > 1 && typeof agreement === "string" && <Beside>{t(`reviewers.agree.${agreement}.name`)}</Beside>}
          {all.length > 0 && rounds !== "" && <Beside>{rounds}</Beside>}
          {item.review.length === 0 && item.reviewing === null && item.reviewRounds === null && all.length > 0 && <Beside>{t("item.fromPlan")}</Beside>}
        </>
      }
    >
      <Reviewers item={item.number} {...(all.length < 2 ? { openAsk: 1 } : {})} />
    </ItemLine>
  );
};

/** What takes over when the Builder of an item gets stuck: nothing to read until the item or the plan names one. */
const FallbackLine = ({ item, opened, onOpen }: Readonly<{ item: PlanItem; opened: boolean; onOpen: (opened: boolean) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const lines = numbered(standInsOf(item, usePlanInHand().plan.roles.fallback)).map(({ entry }) => ({ place: PLAN_PLACES.fallback, item: item.number, entry }) as const);
  return (
    <ItemLine icon={IconArrowsExchange} label={t("fallback")} about={plainWords(item.title)} part={AGENT_PARTS.fallback} opened={opened} onOpen={onOpen} says={
        <>
          <Agents lines={lines} />
          {item.fallback.length === 0 && lines.length > 0 && <Beside>{t("item.fromPlan")}</Beside>}
        </>
      }>
      <Fallbacks item={item.number} entries={item.fallback} />
    </ItemLine>
  );
};

/** What takes over for an item: its own list, else the plan's. */
export const standInsOf = (item: PlanItem, plans: PlanItem["fallback"]): PlanItem["fallback"] => (item.fallback.length > 0 ? item.fallback : plans);

/**
 * Who works on one item, a line for each part: who builds it, who reviews it and what takes over,
 * each opened where it stands to change its agent, model, character and skills for this item alone.
 */
export const ItemAgents = ({ item, opened, onOpen, problem }: Readonly<{ item: PlanItem; opened: AgentPart | null; onOpen: (part: AgentPart | null) => void; /** Why a competition could not be started. */ problem: string | null }>) => {
  const { plan } = usePlanInHand();
  const on = (part: AgentPart) => ({ item, opened: opened === part, onOpen: (open: boolean) => { onOpen(open ? part : null); } });
  return (
    <div data-testid="plan-item-roles">
      <BuilderLine {...on(AGENT_PARTS.builder)} />
      <ReviewersLine {...on(AGENT_PARTS.reviewers)} />
      {(standInsOf(item, plan.roles.fallback).length > 0 || opened === AGENT_PARTS.fallback) && <FallbackLine {...on(AGENT_PARTS.fallback)} />}
      {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
    </div>
  );
};
