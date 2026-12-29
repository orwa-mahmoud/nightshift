import { PLAN_PLACES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, SimpleGrid, Stack, Text } from "@mantine/core";
import { Section } from "@shared/ui/Section";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { AssignmentSummary } from "./assignments/AssignmentRow";
import { usePlanInHand } from "./assignments/context";
import { numbered } from "./assignments/Fallbacks";
import type { LineRef } from "./assignments/lines";
import { reviewersOf, saidAt } from "./assignments/lines";
import { TEAM_PARTS, type TeamPart } from "./team-parts";

/** One part of the team: what it is called, who is in it, and the button that opens where it is chosen. */
const Part = ({ part, name, onChange, children }: Readonly<{ part: TeamPart; name: string; onChange: (part: TeamPart) => void; children: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <Stack gap={4} align="flex-start" role="group" aria-label={name} data-testid="team-part" data-part={part}>
      <Text size="sm" fw={500}>{name}</Text>
      {children}
      <Button size="compact-xs" variant="light" aria-label={`${t("changeRoles")}: ${name}`} onClick={() => { onChange(part); }}>{t("changeRoles")}</Button>
    </Stack>
  );
};

/** Who works on the whole plan, above its items: the Coordinator, its Builders and who reviews every item, each with the way to where it is chosen. */
export const PlanTeam = ({ onChange }: Readonly<{ onChange: (part: TeamPart) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { plan } = usePlanInHand();
  const { builders } = plan.team;
  const reviewers = reviewersOf(plan, null);
  const buildersSay = (): string => {
    if (builders === null) return t("team.builders.contract");
    return builders.atOnce === 0 ? t("team.builders.none") : t("team.builders.upTo", { number: builders.atOnce });
  };
  const who = (line: LineRef) => <AssignmentSummary line={line} said={saidAt(plan, line)} />;
  return (
    <Section title={t("team.summary")}>
      <SimpleGrid cols={{ base: 1, sm: Object.values(TEAM_PARTS).length }} spacing="lg" data-testid="plan-team">
        <Part part={TEAM_PARTS.coordinator} name={t("agents.places.coordinator")} onChange={onChange}>
          {who({ place: PLAN_PLACES.coordinator })}
        </Part>
        <Part part={TEAM_PARTS.builders} name={t("team.builders.label")} onChange={onChange}>
          <Text size="sm" {...(builders === null ? { c: "dimmed" } : {})}>{buildersSay()}</Text>
          {numbered((builders?.seats ?? []).map(({ seat }) => seat)).map(({ key, entry }) => <div key={key}>{who({ place: PLAN_PLACES.anyBuilder, entry })}</div>)}
        </Part>
        <Part part={TEAM_PARTS.review} name={t("team.review.label")} onChange={onChange}>
          {numbered(reviewers.length === 0 ? [null] : reviewers).map(({ key, entry }) => <div key={key}>{who({ place: PLAN_PLACES.reviewer, item: null, entry })}</div>)}
        </Part>
      </SimpleGrid>
    </Section>
  );
};
