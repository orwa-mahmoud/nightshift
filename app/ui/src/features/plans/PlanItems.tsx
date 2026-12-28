import type { WorkSuggestion } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, Stack } from "@mantine/core";
import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import { OpenFileLink } from "@shared/records/RecordReader";
import { Section, SectionLabel } from "@shared/ui/Section";
import { IconPlus } from "@tabler/icons-react";
import { useDeferredValue, useState } from "react";
import { useTranslation } from "react-i18next";
import { AssignedAgents, assignedInAll } from "./assignments/AssignedAgents";
import { usePlanInHand } from "./assignments/context";
import { ItemEditor, type ItemWords } from "./ItemEditor";
import { PlanItemCard } from "./PlanItemCard";
import type { PlanPart } from "./PlanLacks";

/** How many items the page opens with. A long plan's others follow right after, so the page can be read and used meanwhile. */
const FIRST_DRAWN = 20;

/** What a click elsewhere on the page asked to open, with a number that grows with each ask. */
export interface Picked {
  readonly place: PlanPart;
  readonly ask: number;
}

/** The button that adds an item, or the form that writes it. */
const AddItem = ({ open, onOpen }: Readonly<{ open: boolean; onOpen: (open: boolean) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan } = usePlanInHand();
  const addButton = useOpenerFocus(open);
  if (open) return <ItemEditor projectId={projectId} planKey={plan.key} item={null} fields={plan.itemFields} onClose={() => { onOpen(false); }} />;
  return (
    <Group>
      <Button ref={addButton} size="xs" variant="light" leftSection={<IconPlus size={14} />} onClick={() => { onOpen(true); }}>
        {t("edit.add")}
      </Button>
    </Group>
  );
};

/** Who the plan's items are assigned to, and the plan's own file. */
const AboutItems = () => {
  const { projectId, plan } = usePlanInHand();
  return (
    <Group gap="md" align="center">
      {/* The Coordinator alone is no news: who works says the rest. */}
      {assignedInAll(plan.assigned) > 1 && <AssignedAgents assigned={plan.assigned} />}
      {plan.path !== null && <OpenFileLink projectId={projectId} path={plan.path} />}
    </Group>
  );
};

/** The items of the plan in hand, each to read and change, and a way to add another. */
export const PlanItems = ({ picked, suggestions }: Readonly<{ picked: Picked | null; suggestions: readonly WorkSuggestion[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan } = usePlanInHand();
  const { items } = plan;
  const whole = useDeferredValue(true, false);
  /** The form for another item is open; null until the person decides, and then a plan with nothing in it opens it. */
  const [adding, setAdding] = useState<boolean | null>(null);
  // It opens once and stays: an item added elsewhere meanwhile must not take away what is being typed.
  if (items.length === 0 && adding === null) setAdding(true);
  /** What was being written in an item that someone else took out of the plan. */
  const [lost, setLost] = useState<ItemWords | null>(null);
  const pickedOf = (item: number) => (picked !== null && "item" in picked.place && picked.place.item === item ? { part: picked.place.part, ask: picked.ask } : null);
  return (
    <Section>
      <Group justify="space-between" gap="xs">
        <SectionLabel>{t("items")}</SectionLabel>
        <AboutItems />
      </Group>
      {(whole ? items : items.slice(0, FIRST_DRAWN)).map((item) => (
        <PlanItemCard key={item.id ?? String(item.number)} item={item} picked={pickedOf(item.number)} suggestion={suggestions.find((each) => each.item === item.id) ?? null} onLost={setLost} />
      ))}
      {lost !== null && (
        <Stack gap="xs" data-testid="lost-item">
          <Alert color="yellow" variant="light" role="alert">{t("edit.goneMeanwhile")}</Alert>
          <ItemEditor projectId={projectId} planKey={plan.key} item={null} words={lost} fields={plan.itemFields} onClose={() => { setLost(null); }} />
        </Stack>
      )}
      <AddItem open={adding === true} onOpen={setAdding} />
    </Section>
  );
};
