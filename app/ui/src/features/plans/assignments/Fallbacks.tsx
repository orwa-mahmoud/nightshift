import type { Assignment } from "@contracts/plans";
import { PLAN_PLACES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { useListFocus } from "@shared/hooks/use-list-focus";
import { withKeys } from "@shared/ui/keys";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { AddAgent } from "./AddAgent";
import { AssignmentRow } from "./AssignmentRow";
import { usePlanInHand } from "./context";
import { useLine } from "./use-line";

/** A list's entries with a key each, and their number from 1. */
export const numbered = (all: readonly (Assignment | null)[]) => withKeys(all, () => "entry").map(({ key, item }, index) => ({ key, said: item, entry: index + 1 }));

/** What takes over, in order, when a Builder gets stuck or runs out: of one item, or of every item that names none. */
export const Fallbacks = ({ item, entries, openAsk }: Readonly<{ item: number | null; entries: readonly Assignment[]; openAsk?: number | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan, choices } = usePlanInHand();
  const { write, pending, problem } = useLine(projectId, plan);
  const { list, askFocus } = useListFocus(pending);
  const at = (entry: number) => ({ place: PLAN_PLACES.fallback, item, entry }) as const;
  return (
    <Stack gap="xs" ref={list} tabIndex={-1} role="group" aria-label={t("fallback")} data-testid="fallbacks">
      <Text size="xs" c="dimmed">{t("agents.fallbackWhen")}</Text>
      {numbered(entries).map(({ key, entry }) => (
        <AssignmentRow key={key} line={at(entry)} needsAgent onRemove={() => { askFocus(); write(at(entry), null); }} {...(openAsk === undefined ? {} : { openAsk })} />
      ))}
      {entries.length === 0 && item !== null && plan.roles.fallback.length > 0 && (
        <Text size="xs" c="dimmed">{t("agents.fallbackFromPlan")}</Text>
      )}
      <AddAgent label={t("agents.addFallback")} choices={choices.builder} disabled={pending} onAdd={(said) => { write(at(entries.length + 1), said); }} />
      {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
    </Stack>
  );
};
