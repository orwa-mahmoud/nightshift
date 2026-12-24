import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import type { Plan, PlanSection } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack } from "@mantine/core";
import { PlanContract } from "@shared/records/PlanView";
import { IconPlus } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { TextEditor } from "./TextEditor";

const NO_SECTION: PlanSection = { heading: "", text: "", revision: "" };

/** One section of a plan's contract as it is now; an empty one when the contract has none by that heading. */
export const sectionOf = (plan: Plan, heading: string): PlanSection => plan.sections.find((section) => section.heading.toLowerCase() === heading.toLowerCase()) ?? NO_SECTION;

/** A plan's contract: its sections to read, each with a way to change it, and a new one. */
export const ContractEditor = ({ projectId, plan }: Readonly<{ projectId: string; plan: Plan }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  /** The section being written, by its heading; null for a new one, undefined while none is. */
  const [editing, setEditing] = useState<string | null | undefined>(undefined);
  const addButton = useOpenerFocus(editing !== undefined);
  const close = () => { setEditing(undefined); };
  if (editing !== undefined) return <TextEditor projectId={projectId} planKey={plan.key} heading={editing} part={editing === null ? NO_SECTION : sectionOf(plan, editing)} taken={plan.sections.map((section) => section.heading)} onClose={close} />;
  return (
    <Stack gap="sm">
      <PlanContract plan={plan} onEdit={setEditing} />
      <Group>
        <Button ref={addButton} size="xs" variant="light" leftSection={<IconPlus size={14} />} onClick={() => { setEditing(null); }}>
          {t("edit.addSection")}
        </Button>
      </Group>
    </Stack>
  );
};
