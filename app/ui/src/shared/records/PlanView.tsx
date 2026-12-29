import type { Assignment, ItemState, Plan, PlanCompetition, PlanItem } from "@contracts/plans";
import { ITEM_STATES, REVIEW_CHOICES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Accordion, Badge, Button, Code, Group, Stack, Text } from "@mantine/core";
import { usePlainView } from "@shared/characters/characters";
import { useFormat } from "@shared/format";
import { Blocks } from "@shared/markdown/Blocks";
import { InlineText } from "@shared/markdown/InlineText";
import type { Block, RecordSection } from "@shared/markdown/parse";
import { recordParts, sectionKey } from "@shared/markdown/parse";
import { useAssignmentName } from "@shared/agents/use-assignment-name";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { byCategory } from "./check-categories";
import { RecordPart } from "./RecordPart";
import { useLimitWords } from "./use-limit-words";

/** The contract section that holds a plan's gates. */
const GATES_SECTION = "gates";

export const ITEM_STATE_COLOURS: Readonly<Record<ItemState, string>> = {
  [ITEM_STATES.open]: "gray",
  [ITEM_STATES.ticked]: "teal",
  [ITEM_STATES.stopped]: "orange",
};

/** A plan's contract taken apart: what it opens with, its gates section, and its other sections in order. */
const planContractParts = (contract: string): { readonly sections: readonly RecordSection[]; readonly gates: RecordSection | null } => {
  const parts = recordParts(contract);
  const lead: RecordSection[] = parts.lead.length === 0 ? [] : [{ heading: "", blocks: parts.lead }];
  const gates = parts.sections.find((section) => sectionKey(section.heading) === GATES_SECTION) ?? null;
  return { sections: [...lead, ...parts.sections.filter((section) => section !== gates)], gates };
};

/** Whether `block` is a list of commands that `commands` already holds, each item one code span. */
const listsOnly = (block: Block, commands: readonly string[]): boolean =>
  block.kind === "list" &&
  block.items.every((item) => item.children.length === 0 && item.inline.length === 1 && item.inline[0]?.kind === "code" && commands.includes(item.inline[0].text));

/** A plan's gates: what the contract says about them, and each command it names by category. */
export const PlanGates = ({ plan }: Readonly<{ plan: Plan }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tShifts } = useTranslation(NAMESPACES.shifts);
  const { gates } = useMemo(() => planContractParts(plan.contract), [plan.contract]);
  // What the gates section says beyond the commands, which are listed below by category.
  const said = (gates?.blocks ?? []).filter((block) => !listsOnly(block, plan.gates));
  return (
    <Stack gap="sm" data-testid="plan-gates">
      {said.length > 0 && <Blocks blocks={said} />}
      {plan.gates.length === 0 ? (
        <Text size="sm" c="dimmed">
          {t("gates.none")}
        </Text>
      ) : (
        byCategory(plan.gates, (command) => command).map(([category, commands]) => (
          <Group key={category} gap="xs" align="flex-start" wrap="nowrap" data-category={category}>
            <Text size="xs" c="dimmed" tt="uppercase" fw={500} w={120} style={{ flex: "none" }}>
              {tShifts(`checks.categories.${category}`)}
            </Text>
            <Stack gap={4}>
              {commands.map((command) => (
                <Code key={command} dir="ltr" data-testid="plan-gate" style={{ overflowWrap: "anywhere" }}>
                  {command}
                </Code>
              ))}
            </Stack>
          </Group>
        ))
      )}
    </Stack>
  );
};

/** A plan's contract as its sections, each opened on its own, read as text and never as Markdown; with `onEdit`, each can be changed. */
export const PlanContract = ({ plan, onEdit }: Readonly<{ plan: Plan; onEdit?: ((heading: string) => void) | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { sections } = useMemo(() => planContractParts(plan.contract), [plan.contract]);
  const keyOf = (section: RecordSection, index: number) => `${String(index)}-${section.heading}`;
  if (sections.length === 0) {
    return (
      <Text size="sm" c="dimmed">
        {t("contractEmpty")}
      </Text>
    );
  }
  return (
    <Accordion multiple variant="separated" defaultValue={[]} data-testid="plan-contract">
      {sections.map((section, index) => (
        <Accordion.Item key={keyOf(section, index)} value={keyOf(section, index)}>
          <Accordion.Control>{section.heading === "" ? t("contractOpening") : <InlineText text={section.heading} />}</Accordion.Control>
          <Accordion.Panel>
            <Blocks blocks={section.blocks} />
            {onEdit !== undefined && section.heading !== "" && (
              <Group justify="flex-end">
                <Button size="compact-xs" variant="subtle" aria-label={`${t("changeRoles")}: ${section.heading}`} onClick={() => { onEdit(section.heading); }}>
                  {t("changeRoles")}
                </Button>
              </Group>
            )}
          </Accordion.Panel>
        </Accordion.Item>
      ))}
    </Accordion>
  );
};

/** A plan's items as they stand: each one's place, state and who it names. An item not yet given an id shows like any other. */
export const PlanItems = ({ items }: Readonly<{ items: readonly PlanItem[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tShifts } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const plain = usePlainView();
  const assignmentName = useAssignmentName();
  /** Who a line names; in plain view its agent alone. */
  const nameOf = ({ character, ...agent }: Assignment): string => assignmentName(plain || character === undefined ? agent : { ...agent, character });
  const limitWords = useLimitWords();
  /** Who reviews, with several how they agree, and for how many rounds. */
  const reviewSaid = ({ review, reviewing, reviewRounds }: PlanItem): string => {
    if (review === REVIEW_CHOICES.none) return t("reviewNone");
    const names = format.names(review.map(nameOf));
    const how = [review.length > 1 && typeof reviewing === "string" ? t(`reviewers.agree.${reviewing}.name`) : "", limitWords(reviewRounds)].filter((part) => part !== "");
    return how.length === 0 ? names : `${names} (${how.join(" · ")})`;
  };
  const judgedBy = ({ judge, strategy }: PlanCompetition): string => {
    const names = format.names([...(judge.coordinator ? [t("agents.places.coordinator")] : []), ...judge.agents.map(nameOf), ...(judge.person ? [t("competition.you")] : [])]);
    const judged = t("competition.judgedBy", { names });
    if (strategy === null) return judged;
    const strategyName = t(`competition.strategy.${strategy}.name`);
    return `${judged} · ${strategyName}`;
  };
  return (
    <Stack gap="xs" component="ol" m={0} p={0} style={{ listStyle: "none" }} data-testid="plan-items">
      {items.map((item) => (
        <Group key={item.number} component="li" gap="sm" wrap="nowrap" align="flex-start" data-testid="plan-item-line">
          <Text size="sm" c="dimmed" w={28} ta="end" style={{ flex: "none", fontVariantNumeric: "tabular-nums" }}>
            {item.number}
          </Text>
          <Stack gap={2} miw={0} style={{ flex: 1 }}>
            <Text size="sm" fw={500} style={{ overflowWrap: "anywhere" }}>
              <InlineText text={item.title} />
            </Text>
            <Text size="xs" c="dimmed">
              {[
                item.builder === null ? null : `${t("builtBy")}: ${nameOf(item.builder)}`,
                item.review.length === 0 ? null : `${t("review")}: ${reviewSaid(item)}`,
                item.fallback.length === 0 ? null : `${t("fallback")}: ${format.names(item.fallback.map(nameOf))}`,
                item.competition === null ? null : t("competition.inPlan", { count: item.competition.count, pace: item.competition.paceWords }),
                item.competition === null ? null : t("competition.builtBy", { names: format.names(item.competition.candidates.map((lane) => (lane === null ? t("competition.itemsBuilder") : nameOf(lane)))) }),
                item.repositories === null ? null : `${t("repositories.label")}: ${format.names(item.repositories)}`,
                item.competition === null ? null : judgedBy(item.competition),
              ]
                .filter((part) => part !== null)
                .join(" · ")}
            </Text>
          </Stack>
          <Badge variant="light" color={ITEM_STATE_COLOURS[item.state]} style={{ flex: "none" }}>
            {tShifts(`item.${item.state}`)}
          </Badge>
        </Group>
      ))}
    </Stack>
  );
};

/** A plan laid out by its parts: its gates, its items and its contract. */
export const PlanView = ({ plan }: Readonly<{ plan: Plan }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <Stack gap="md" data-testid="plan-view">
      <RecordPart title={t("gates.label")} part="gates">
        <PlanGates plan={plan} />
      </RecordPart>
      <RecordPart title={t("items")} part="items">
        <PlanItems items={plan.items} />
      </RecordPart>
      <RecordPart title={t("contract")} part="contract">
        <PlanContract plan={plan} />
      </RecordPart>
    </Stack>
  );
};
