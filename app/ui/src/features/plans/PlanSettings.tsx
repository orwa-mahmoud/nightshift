import { NAMESPACES } from "@core/constants";
import type { HeldProfile, SeatRole } from "@contracts/plans";
import type { ModelChoice } from "@shared/agents/use-agents";
import { HeldProfileCopy } from "@shared/settings/fields/ChoiceField";
import { RuleSettings } from "@shared/settings/RuleSettings";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";
import { PlanProfile } from "./PlanProfile";
import { ProjectDefaults } from "./ProjectDefaults";

/** How the plan's shift runs: its own rules, and who works for the project where a plan names nobody. */
export const PlanSettings = ({ projectId, planKey, held, choices }: Readonly<{ projectId: string; planKey: string; held: HeldProfile | null; choices: Readonly<Record<SeatRole, readonly ModelChoice[]>> }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <>
      <Section title={t("shift.label")}>
        <HeldProfileCopy value={held}>
          <RuleSettings projectId={projectId} place={{ kind: "plan", planKey }} underProfile={held !== null && <PlanProfile projectId={projectId} planKey={planKey} held={held} />} />
        </HeldProfileCopy>
      </Section>
      <Section title={t("defaults.label")}>
        <ProjectDefaults projectId={projectId} choices={choices} />
      </Section>
    </>
  );
};
