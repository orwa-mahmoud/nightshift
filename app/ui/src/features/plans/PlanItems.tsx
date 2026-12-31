import type { PlanItem, PlanLack, PlanOrder, WorkSuggestion } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, Stack } from "@mantine/core";
import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import { Section, SectionLabel } from "@shared/ui/Section";
import { IconPlus } from "@tabler/icons-react";
import { useDeferredValue, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { AssignedAgents, assignedInAll } from "./assignments/AssignedAgents";
import { usePlanInHand } from "./assignments/context";
import { AGENT_PARTS } from "./assignments/ItemAgents";
import type { ItemDraft } from "@shared/items/draft";
import { ItemEditor } from "@shared/items/ItemEditor";
import { PlanItemCard } from "./PlanItemCard";
import { planList } from "./action-keys";
import type { PlanPart } from "./PlanLacks";

/** How many items the page opens with. A long plan's others follow right after, so the page can be read and used meanwhile. */
const FIRST_DRAWN = 20;

/** What a click elsewhere on the page asked to open, with a number that grows with each ask. */
export interface Picked {
  readonly place: PlanPart;
  readonly ask: number;
}

/** The button that adds an item, or the form that writes it. */
const AddItem = ({ open, onOpen, onAdded }: Readonly<{ open: boolean; onOpen: (open: boolean) => void; /** Goes on to who works on the item just added. */ onAdded: (id: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan } = usePlanInHand();
  const addButton = useOpenerFocus(open);
  if (open) {
    return (
      <Section title={t("edit.add")}>
        <ItemEditor list={planList(projectId, plan.key)} item={null} fields={plan.itemFields} before={plan.items} onAdded={onAdded} onClose={() => { onOpen(false); }} />
      </Section>
    );
  }
  return (
    <Group>
      <Button ref={addButton} size="xs" variant="light" leftSection={<IconPlus size={14} />} onClick={() => { onOpen(true); }}>
        {t("edit.add")}
      </Button>
    </Group>
  );
};

const NO_LACKS: readonly PlanLack[] = [];
const NOTHING: readonly number[] = [];

/** What the plan is said to lack about each item, by its number. The same until the plan changes, so an item is drawn again only then. */
const useLacksByItem = (lacks: readonly PlanLack[]): ReadonlyMap<number, readonly PlanLack[]> =>
  useMemo(() => {
    const numbers = [...new Set(lacks.flatMap(({ items }) => items))];
    return new Map(numbers.map((number) => [number, lacks.filter(({ items }) => items.includes(number))]));
  }, [lacks]);

/** The items of the plan in hand, each to read and change, and a way to add another. */
export const PlanItems = ({ picked, suggestions, order, onGates }: Readonly<{ picked: Picked | null; suggestions: readonly WorkSuggestion[]; /** What each open item waits for. */ order: PlanOrder["items"]; /** Opens the gates, which hold for every item. */ onGates: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan } = usePlanInHand();
  const { items } = plan;
  const lacks = useLacksByItem(plan.lacks);
  const whole = useDeferredValue(true, false);
  /** The form for another item is open; null until the person decides, and then a plan with nothing in it opens it. */
  const [adding, setAdding] = useState<boolean | null>(null);
  // It opens once and stays: an item added elsewhere meanwhile must not take away what is being typed.
  if (items.length === 0 && adding === null) setAdding(true);
  /** What was being written in an item that someone else took out of the plan. */
  const [lost, setLost] = useState<ItemDraft | null>(null);
  /** The item added a moment ago to go on with who works on it. */
  const [added, setAdded] = useState<string | null>(null);
  const pickedOf = ({ id, number }: PlanItem) => {
    if (picked !== null && "item" in picked.place && picked.place.item === number) return { part: picked.place.part, ask: picked.ask };
    return added !== null && added === id ? { part: AGENT_PARTS.builder, ask: 0 } : null;
  };
  return (
    <Stack component="section" gap="sm">
      <Group justify="space-between" gap="xs">
        <SectionLabel>{t("items")}</SectionLabel>
        {/* The Coordinator alone is no news: who works says the rest. */}
        {assignedInAll(plan.assigned) > 1 && <AssignedAgents assigned={plan.assigned} />}
      </Group>
      {(whole ? items : items.slice(0, FIRST_DRAWN)).map((item) => (
        <PlanItemCard key={item.id ?? String(item.number)} item={item} picked={pickedOf(item)} suggestion={suggestions.find((each) => each.item === item.id) ?? null} waitsFor={order.find((each) => each.number === item.number)?.waitsFor ?? NOTHING} lacks={lacks.get(item.number) ?? NO_LACKS} onLost={setLost} onGates={onGates} />
      ))}
      {lost !== null && (
        <Section>
          <Stack gap="xs" data-testid="lost-item">
            <Alert color="yellow" variant="light" role="alert">{t("edit.goneMeanwhile")}</Alert>
            <ItemEditor list={planList(projectId, plan.key)} item={null} words={lost} fields={plan.itemFields} onClose={() => { setLost(null); }} />
          </Stack>
        </Section>
      )}
      <AddItem open={adding === true} onOpen={setAdding} onAdded={setAdded} />
    </Stack>
  );
};
