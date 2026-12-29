import type { PlanItem } from "@contracts/plans";
import { ITEM_STATES, PLAN_PLACES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { StateView } from "@shared/ui/StateView";
import { IconTrophy, IconUsers } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { AssignedAgents, assignedInAll } from "./AssignedAgents";
import { AssignmentRow, AssignmentSummary } from "./AssignmentRow";
import { Competition } from "./Competition";
import { usePlanInHand } from "./context";
import { Fallbacks, numbered } from "./Fallbacks";
import type { LineRef } from "./lines";
import { reviewersOf, saidAt } from "./lines";
import { Reviewers } from "./Reviewers";
import { FIRST_CANDIDATES, useCompete } from "./use-compete";
import { useAgentWords } from "./use-words";
import { plainWords } from "@shared/markdown/parse";

/** The places of one item to read at a glance: who builds it and who reviews it, nobody included, and every other one its own lines or the plan's name someone for. */
const useNamedPlaces = (item: PlanItem): readonly LineRef[] => {
  const { plan } = usePlanInHand();
  const builder = item.competition === null ? [{ place: PLAN_PLACES.builder, item: item.number } as const] : [];
  const candidates = numbered(item.competition?.candidates ?? []).map(({ entry }) => ({ place: PLAN_PLACES.candidate, item: item.number, entry }) as const);
  const judges = numbered(item.competition?.judge.agents ?? []).map(({ entry }) => ({ place: PLAN_PLACES.judge, item: item.number, entry }) as const);
  const reviewers = numbered(reviewersOf(plan, item.number)).map(({ entry }) => ({ place: PLAN_PLACES.reviewer, item: item.number, entry }) as const);
  const fallback = numbered(item.fallback.length > 0 ? item.fallback : plan.roles.fallback).map(({ entry }) => ({ place: PLAN_PLACES.fallback, item: item.number, entry }) as const);
  return [...builder, ...candidates, ...judges, ...(reviewers.length === 0 ? [{ place: PLAN_PLACES.reviewer, item: item.number, entry: 1 } as const] : reviewers), ...fallback];
};

/** What a place says when its item is silent: the plan's line for it. */
const useSaid = () => {
  const { plan } = usePlanInHand();
  return (line: LineRef) => saidAt(plan, line) ?? ("item" in line && (line.place === PLAN_PLACES.reviewer || line.place === PLAN_PLACES.builder || line.place === PLAN_PLACES.fallback) ? saidAt(plan, { ...line, item: null }) : null);
};

/**
 * Who works on one item: read at a glance, and on demand every role, candidate and Judge with the
 * model, character and skills it has for this item alone.
 */
export const ItemAgents = ({ item, openAsk }: Readonly<{ item: PlanItem; /** Grows each time something elsewhere asks to change who works it. */ openAsk: number | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const { projectId, plan } = usePlanInHand();
  const words = useAgentWords(projectId);
  const places = useNamedPlaces(item);
  const said = useSaid();
  const [changing, setChanging] = useState(false);
  const competing = useCompete(item);
  const [answered, setAnswered] = useState<number | undefined>(undefined);
  if (openAsk !== answered) {
    setAnswered(openAsk);
    if (openAsk !== undefined) setChanging(true);
  }
  const change = changing ? tCommon("actions.close") : t("agents.change");
  const atAGlance = changing ? null : (
    <Group gap="lg" style={{ rowGap: 6 }} data-testid="plan-item-roles">
      {places.map((line) => (
        <Group key={JSON.stringify(line)} gap={6} data-place={line.place}>
          <Text size="xs" c="dimmed">{words.role(line, reviewersOf(plan, item.number).length > 1)}:</Text>
          <AssignmentSummary line={line} said={said(line)} />
        </Group>
      ))}
      {item.competition !== null && (
        <Group gap={6}>
          <Text size="xs" c="dimmed">{t("competition.strategy.label")}:</Text>
          {item.competition.strategy !== null && <Text size="sm">{t(`competition.strategy.${item.competition.strategy}.name`)}</Text>}
          {item.competition.unworkable !== null && <Text size="sm" c="orange" role="status">{t(`competition.unworkable.${item.competition.unworkable.kind}`, { words: item.competition.unworkable.words ?? "" })}</Text>}
        </Group>
      )}
    </Group>
  );
  return (
    <Stack gap="sm" data-testid="item-agents">
      {/* One agent is named below; several are counted by role first. */}
      {item.state === ITEM_STATES.open && assignedInAll(item.assigned) > 1 && <AssignedAgents assigned={item.assigned} />}
      {atAGlance}
      <Group gap="xs">
        <Button size="compact-xs" variant="light" leftSection={<IconUsers size={14} />} aria-expanded={changing} aria-label={changing ? `${change}: ${t("agents.of", { title: plainWords(item.title) })}` : `${change}: ${plainWords(item.title)}`} onClick={() => { setChanging(!changing); }}>
          {change}
        </Button>
        {item.competition === null && item.state === ITEM_STATES.open && !changing && (
          <Button size="compact-xs" variant="subtle" leftSection={<IconTrophy size={14} />} loading={competing.pending} aria-label={`${t("competition.compete")}: ${plainWords(item.title)}`} onClick={() => { competing.change({ count: FIRST_CANDIDATES }); setChanging(true); }}>
            {t("competition.compete")}
          </Button>
        )}
      </Group>
      {competing.problem !== null && <StateView state={{ kind: "failed", message: competing.problem }} />}
      {changing && (
        <Stack gap="md">
          <Stack gap="xs">
            <AssignmentRow line={{ place: PLAN_PLACES.builder, item: item.number }} {...(openAsk === undefined || item.competition !== null ? {} : { openAsk })}>
              {item.competition !== null && <Text size="xs" c="dimmed">{t("competition.ownBuilder")}</Text>}
            </AssignmentRow>
            <Reviewers item={item.number} />
          </Stack>
          <Stack gap="xs">
            <Text size="sm" fw={500}>{t("fallback")}</Text>
            <Fallbacks item={item.number} entries={item.fallback} />
          </Stack>
          <Competition item={item} />
        </Stack>
      )}
    </Stack>
  );
};
