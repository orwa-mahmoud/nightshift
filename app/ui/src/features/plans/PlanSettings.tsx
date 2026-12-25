import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import type { Plan } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group } from "@mantine/core";
import { PlanGates } from "@shared/records/PlanView";
import { RuleSettings } from "@shared/settings/RuleSettings";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";
import { sectionOf } from "./ContractEditor";
import { GATES_HEADING, TextEditor } from "./TextEditor";

interface PlanSettingsProps {
  readonly projectId: string;
  readonly planKey: string;
  readonly plan: Plan;
  readonly editingGates: boolean;
  readonly onEditGates: (editing: boolean) => void;
}

/** How the plan's shift runs: the checks it must pass, and its own rules. */
export const PlanSettings = ({ projectId, planKey, plan, editingGates, onEditGates }: PlanSettingsProps) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const editButton = useOpenerFocus(editingGates);
  return (
    <>
      <Section title={t("gates.label")}>
        {editingGates ? (
          <TextEditor projectId={projectId} planKey={planKey} heading={GATES_HEADING} part={sectionOf(plan, GATES_HEADING)} commands={plan.gates} onClose={() => { onEditGates(false); }} />
        ) : (
          <Group justify="space-between" wrap="nowrap" align="flex-start">
            <PlanGates plan={plan} />
            <Button ref={editButton} size="compact-xs" variant="subtle" style={{ flex: "none" }} onClick={() => { onEditGates(true); }}>
              {t("changeRoles")}
            </Button>
          </Group>
        )}
      </Section>
      <Section title={t("shift.label")}>
        <RuleSettings projectId={projectId} place={{ kind: "plan", planKey }} />
      </Section>
    </>
  );
};
