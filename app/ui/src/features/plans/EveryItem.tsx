import { PLAN_PLACES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { PlanGates } from "@shared/records/PlanView";
import { useLimitWords } from "@shared/records/use-limit-words";
import { Section } from "@shared/ui/Section";
import { IconArrowsExchange, IconChecklist, IconHammer, IconRoute, IconSchool, IconUserCheck, IconUsersGroup } from "@tabler/icons-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { AssignmentRow } from "./assignments/AssignmentRow";
import { BuildersFields } from "./assignments/BuildersFields";
import { usePlanInHand } from "./assignments/context";
import { Fallbacks, numbered } from "./assignments/Fallbacks";
import { Agents, Beside } from "./assignments/ItemAgents";
import { reviewersOf } from "./assignments/lines";
import { Reviewers } from "./assignments/Reviewers";
import { EVERY_PARTS, type EveryPart } from "./every-parts";
import { SectionForm } from "./contract/SectionForm";
import { AddParts, ItemLine } from "@shared/items/ItemLine";
import parts from "@shared/items/item-parts.module.css";
import { PlanSkills, usePlanSkills } from "./PlanSkills";

const COORDINATOR = { place: PLAN_PLACES.coordinator } as const;
const BUILDER = { place: PLAN_PLACES.builder, item: null } as const;

/**
 * What holds for every item of the plan, said once above them in the same lines an item has: who runs
 * the plan and who builds, reviews and takes over, with which skills, and the gates. An item shows what
 * it takes from here. What the plan does not say is a button that adds it.
 */
export const EveryItem = ({ picked }: Readonly<{ /** The line a click elsewhere asked to open, with a number that grows with each ask. */ picked: { readonly part: EveryPart; readonly ask: number } | null }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const limitWords = useLimitWords();
  const { projectId, plan } = usePlanInHand();
  const skills = usePlanSkills();
  const [opened, setOpened] = useState<EveryPart | null>(null);
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (picked === null) return;
    setOpened(picked.part);
    root.current?.scrollIntoView({ block: "nearest" });
  }, [picked?.ask]);
  const about = t("team.every.label");
  const { builders } = plan.team;
  const { roles } = plan;
  const reviewers = reviewersOf(plan, null);
  const using = skills.shown.filter((skill) => skill.on).map(({ key }) => key);
  const rounds = limitWords(roles.reviewRounds);
  const on = (part: EveryPart) => ({ about, part, opened: opened === part, onOpen: (open: boolean) => { setOpened(open ? part : null); } });
  const buildersSay = (): string => {
    if (builders === null) return t("team.builders.contract");
    return builders.atOnce === 0 ? t("team.builders.none") : t("team.builders.upTo", { number: builders.atOnce });
  };
  /** The lines a plan may leave out: each with its name, its mark and whether the plan says it. */
  const optional = [
    { part: EVERY_PARTS.builder, icon: IconHammer, label: t("team.every.builder"), said: roles.builder !== null },
    { part: EVERY_PARTS.reviewers, icon: IconUserCheck, label: t("reviewers.label"), said: reviewers.length > 0 || roles.review.length > 0 },
    { part: EVERY_PARTS.fallback, icon: IconArrowsExchange, label: t("fallback"), said: roles.fallback.length > 0 },
    { part: EVERY_PARTS.skills, icon: IconSchool, label: t("skills.label"), said: using.length > 0 },
    { part: EVERY_PARTS.gates, icon: IconChecklist, label: t("gates.label"), said: plan.gatesText.text !== "" },
  ] as const;
  const isShown = (part: EveryPart): boolean => opened === part || optional.some((each) => each.part === part && each.said);
  return (
    <Section title={about}>
      <Text size="sm" c="dimmed">{t("team.every.hint")}</Text>
      <div ref={root} className={parts.lines} data-testid="every-item">
        <ItemLine icon={IconRoute} label={t("agents.places.coordinator")} {...on(EVERY_PARTS.coordinator)} says={<Agents lines={[COORDINATOR]} />}>
          <AssignmentRow line={COORDINATOR} openAsk={1} />
          <Text size="xs" c="dimmed">{t(plan.team.coordinator === null ? "team.main.says.none" : "team.main.says.some")}</Text>
        </ItemLine>
        <ItemLine
          icon={IconUsersGroup}
          label={t("team.builders.label")}
          {...on(EVERY_PARTS.builders)}
          says={
            <>
              <Text size="sm" {...(builders === null ? { c: "dimmed" } : {})}>{buildersSay()}</Text>
              <Agents lines={numbered((builders?.seats ?? []).map(({ seat }) => seat)).map(({ entry }) => ({ place: PLAN_PLACES.anyBuilder, entry }) as const)} bare />
            </>
          }
        >
          <BuildersFields />
        </ItemLine>
        {isShown(EVERY_PARTS.builder) && (
          <ItemLine icon={IconHammer} label={t("team.every.builder")} {...on(EVERY_PARTS.builder)} says={<Agents lines={[BUILDER]} />}>
            <AssignmentRow line={BUILDER} openAsk={1} />
          </ItemLine>
        )}
        {isShown(EVERY_PARTS.reviewers) && (
          <ItemLine
            icon={IconUserCheck}
            label={t("reviewers.label")}
            {...on(EVERY_PARTS.reviewers)}
            says={
              <>
                <Agents lines={numbered(reviewers.length === 0 ? [null] : reviewers).map(({ entry }) => ({ place: PLAN_PLACES.reviewer, item: null, entry }) as const)} />
                {rounds !== "" && <Beside>{rounds}</Beside>}
              </>
            }
          >
            <Reviewers item={null} {...(reviewers.length < 2 ? { openAsk: 1 } : {})} />
            <Text size="xs" c="dimmed">{t("team.review.says")}</Text>
          </ItemLine>
        )}
        {isShown(EVERY_PARTS.fallback) && (
          <ItemLine icon={IconArrowsExchange} label={t("fallback")} {...on(EVERY_PARTS.fallback)} says={<Agents lines={numbered(roles.fallback).map(({ entry }) => ({ place: PLAN_PLACES.fallback, item: null, entry }) as const)} />}>
            <Fallbacks item={null} entries={roles.fallback} />
          </ItemLine>
        )}
        {isShown(EVERY_PARTS.skills) && (
          <ItemLine icon={IconSchool} label={t("skills.label")} {...on(EVERY_PARTS.skills)} says={<Text size="sm">{format.names(using)}</Text>}>
            <PlanSkills skills={skills} />
          </ItemLine>
        )}
        {isShown(EVERY_PARTS.gates) && (
          <ItemLine icon={IconChecklist} label={t("gates.label")} {...on(EVERY_PARTS.gates)} says={<PlanGates plan={plan} />}>
            <SectionForm projectId={projectId} planKey={plan.key} part="gates" section={plan.gatesText} taken={[]} onClose={() => { setOpened(null); }} />
          </ItemLine>
        )}
      </div>
      <AddParts about={about} parts={optional.filter(({ part }) => !isShown(part)).map(({ part, icon, label }) => ({ part, icon, label, onAdd: () => { setOpened(part); } }))} />
    </Section>
  );
};
