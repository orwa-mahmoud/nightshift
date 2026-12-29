import type { Plan } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Paper, Stack, Text } from "@mantine/core";
import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconPlus } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { NO_SECTION } from "./section";
import { SectionCard } from "./SectionCard";
import { SectionForm } from "./SectionForm";

/** The part being written: the opening, a new section, or one by its heading. */
type Written = { readonly part: "opening" | "new" } | { readonly part: "section"; readonly heading: string };

/** A plan's contract: what binds every item, part by part, each changed where it stands, and a new one. */
export const ContractEditor = ({ projectId, plan }: Readonly<{ projectId: string; plan: Plan }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [written, setWritten] = useState<Written | null>(null);
  const isAdding = written?.part === "new";
  const addButton = useOpenerFocus(isAdding);
  const close = () => { setWritten(null); };
  const taken = plan.sections.map((section) => section.heading);
  const shared = { projectId, planKey: plan.key, taken };
  return (
    <Stack gap="sm" data-testid="plan-contract">
      <Text size="sm" c="dimmed">{t("section.about")}</Text>
      {plan.opening !== undefined && <SectionCard {...shared} section={plan.opening} place={null} editing={written?.part === "opening"} onEdit={(editing) => { setWritten(editing ? { part: "opening" } : null); }} />}
      {plan.sections.map((section, index) => (
        <SectionCard key={section.heading} {...shared} section={section} place={{ at: index + 1, of: plan.sections.length }} editing={written?.part === "section" && written.heading === section.heading} onEdit={(editing) => { setWritten(editing ? { part: "section", heading: section.heading } : null); }} />
      ))}
      {isAdding ? (
        <Paper p="md" radius="lg" className={surfaces.solid}>
          <SectionForm {...shared} part="new" section={NO_SECTION} onClose={close} />
        </Paper>
      ) : (
        <Group>
          <Button ref={addButton} size="xs" variant="light" leftSection={<IconPlus size={14} />} onClick={() => { setWritten({ part: "new" }); }}>
            {t("edit.addSection")}
          </Button>
        </Group>
      )}
    </Stack>
  );
};
