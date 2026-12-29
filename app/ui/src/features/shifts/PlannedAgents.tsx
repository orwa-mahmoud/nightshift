import { AGREEMENTS, type Assignment, REVIEW_CHOICES, type ReviewersSaid } from "@contracts/plans";
import type { ShiftDetail, ShiftItem } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Group, Stack, Text } from "@mantine/core";
import { HostMark } from "@shared/agents/HostMark";
import { seatFrom } from "@shared/agents/seat-from";
import { useAssignmentName } from "@shared/agents/use-assignment-name";
import { Fact } from "@shared/records/RecordPart";
import { useLimitWords } from "@shared/records/use-limit-words";
import { withKeys } from "@shared/ui/keys";
import { IconUser } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { coordinatorModels } from "./shift-insights";

/** One agent of a role: the sign of its host, and its name. */
interface Planned {
  readonly host?: string | undefined;
  readonly name: string;
}

/** A role of an item as its plan fills it. */
export interface PlannedRole {
  readonly label: string;
  readonly agents: readonly Planned[];
  /** What the plan says beside the agents, such as that the line is the shift's own. */
  readonly note?: string | undefined;
}

/** Who a shift's list plans to work on an item, by role: the item's own lines first, then the shift's for every item. */
export const usePlannedRoles = (projectId: string, shift: ShiftDetail, item: ShiftItem): readonly PlannedRole[] => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  const nameOf = useAssignmentName(projectId);
  const limitWords = useLimitWords();
  const { planned } = shift;
  const own = planned?.items.find(({ id }) => id === item.id);
  if (planned === undefined || own === undefined) return [];
  const { roles, builders } = planned;
  const agent = (said: Assignment): Planned => ({ host: said.host, name: nameOf(said) });
  const forAll = t("itemView.forAll");
  /** The item's own line, else the shift's, which says so. */
  const said = <T,>(mine: T | null, shifts: T | null): { readonly line: T | null; readonly note?: string } => (mine !== null || shifts === null ? { line: mine } : { line: shifts, note: forAll });

  /** Who builds when no line names a Builder: any of the shift's, else the Coordinator. */
  const unnamed = (): Omit<PlannedRole, "label"> => {
    if (builders !== null && builders.atOnce > 0) return { agents: builders.seats.map(({ seat }) => agent(seat)), note: tPlans("agents.oneOfTheBuilders") };
    const [ran] = coordinatorModels(shift);
    const main = planned.coordinator ?? (ran === undefined ? undefined : seatFrom({ ...ran, effort: null }));
    return { agents: main === undefined ? [] : [agent(main)], note: tPlans("agents.coordinatorBuilds") };
  };
  const builder = said(own.builder, roles.builder);
  const building = builder.line === null ? unnamed() : { agents: [agent(builder.line)], note: builder.note };

  const saysWho = (review: ReviewersSaid): ReviewersSaid | null => (review.length === 0 ? null : review);
  const review = said(saysWho(own.review), saysWho(roles.review));
  const reviewers = (line: ReviewersSaid): readonly Planned[] => (line === REVIEW_CHOICES.none ? [{ name: tPlans("reviewNone") }] : line.map(agent));
  const reviewing = own.reviewing ?? roles.reviewing ?? AGREEMENTS.coordinator;
  /** How several Reviewers agree, for how many rounds, and whether the line is the shift's own. */
  const reviewNote = (line: ReviewersSaid): string | undefined => {
    const way = line !== REVIEW_CHOICES.none && line.length > 1 && typeof reviewing === "string" ? tPlans(`reviewers.agree.${reviewing}.name`) : undefined;
    const limits = line === REVIEW_CHOICES.none ? "" : limitWords(own.reviewRounds ?? roles.reviewRounds);
    return [way, limits, review.note].filter((part) => part !== undefined && part !== "").join(" · ") || undefined;
  };
  const fallback = said(own.fallback.length === 0 ? null : own.fallback, roles.fallback.length === 0 ? null : roles.fallback);
  const { competition } = own;

  /** The candidates, who judges them and how the winner is found. */
  const competing = (): readonly PlannedRole[] => {
    if (competition === null) return [{ label: tPlans("agents.places.builder"), ...building }];
    const { judge, strategy } = competition;
    const judges = [...judge.agents.map(agent), ...(judge.coordinator ? [{ name: tPlans("agents.coordinatorBuilds") }] : []), ...(judge.person ? [{ name: t("itemView.you") }] : [])];
    return [
      { label: t("itemView.candidates"), agents: competition.candidates.flatMap((line) => (line === null ? building.agents : [agent(line)])), note: t("itemView.pace", { count: competition.count, pace: t(`competition.pace.${competition.pace}`, { defaultValue: competition.paceWords }) }) },
      ...(judges.length === 0 ? [] : [{ label: tPlans("competition.judges"), agents: judges, note: strategy === null ? undefined : t(`competition.strategies.${strategy}`) }]),
    ];
  };

  return [
    ...competing(),
    ...(fallback.line === null ? [] : [{ label: tPlans("fallback"), agents: fallback.line.map(agent), note: fallback.note }]),
    ...(review.line === null ? [] : [{ label: tPlans(review.line !== REVIEW_CHOICES.none && review.line.length > 1 ? "reviewers.label" : "agents.places.reviewer"), agents: reviewers(review.line), note: reviewNote(review.line) }]),
  ];
};

/** The roles of an item, each under its own name with its agents. */
export const PlannedRoles = ({ roles }: Readonly<{ roles: readonly PlannedRole[] }>) => (
  <Stack gap="md">
    {roles.map(({ label, agents, note }) => (
      <Fact key={label} label={label}>
        <Stack gap={4} data-testid="planned-role">
          {withKeys(agents, ({ name }) => name).map(({ key, item: { host, name } }) => (
            <Group key={key} gap={6} wrap="nowrap" align="flex-start">
              {host === undefined ? <IconUser size={18} color="var(--mantine-color-dimmed)" style={{ flex: "none" }} aria-hidden /> : <HostMark host={host} />}
              <span><bdi>{name}</bdi></span>
            </Group>
          ))}
          {note !== undefined && <Text size="xs" c="dimmed">{note}</Text>}
        </Stack>
      </Fact>
    ))}
  </Stack>
);
