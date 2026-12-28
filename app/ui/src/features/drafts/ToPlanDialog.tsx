import type { Draft } from "@contracts/drafts";
import { DRAFT_KINDS, DRAFT_STATES } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, List, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { useActionClick } from "@shared/catalog/use-action-click";
import { InlineText } from "@shared/markdown/InlineText";
import { PlanPicker } from "@shared/plans/PlanPicker";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { DRAFT_ACTIONS } from "./DraftActions";
import { useWhileShown } from "@shared/hooks/use-while-shown";
import { plainWords } from "@shared/markdown/parse";

/** Puts drafts into a plan that waits, or a new one, after showing them in order and what they still wait for. */
export const ToPlanDialog = ({ projectId, chosen, drafts, onClose, onDone }: Readonly<{ projectId: string; chosen: readonly Draft[]; drafts: readonly Draft[]; onClose: () => void; onDone: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const [plan, setPlan] = useState("");
  const closeThis = useWhileShown(onClose);
  const adding = useActionClick(DRAFT_ACTIONS.toPlan, () => {
    onDone();
    closeThis();
  });
  const ids = chosen.map((draft) => draft.id);
  const missing = drafts.filter((other) => other.state === DRAFT_STATES.open && !ids.includes(other.id) && chosen.some((draft) => draft.after.includes(other.id)));
  const ideas = chosen.filter((draft) => draft.kind === DRAFT_KINDS.idea);
  const isNamed = plan.trim() !== "";
  const add = () => { if (isNamed && !adding.pending) adding.send({ projectId, drafts: ids, plan: plan.trim(), newPlan: true }); };
  return (
    <Dialog opened onClose={onClose} title={t("toPlan.title")} radius="lg">
      <form onSubmit={(event) => { event.preventDefault(); add(); }} noValidate>
        <Stack gap="md" data-testid="to-plan">
          <List size="sm" type="ordered">
            {chosen.map((draft) => (
              <List.Item key={draft.id}><InlineText text={draft.title} /></List.Item>
            ))}
          </List>
          {ideas.length > 0 && <Text size="sm">{t("toPlan.ideas", { count: ideas.length })}</Text>}
          {missing.length > 0 && <Text size="sm">{t("toPlan.waits", { titles: format.names(missing.map((draft) => plainWords(draft.title))) })}</Text>}
          <PlanPicker projectId={projectId} label={t("toPlan.plan")} value={plan} onChange={setPlan} />
          <DialogFooter
            note={
              <>
                {adding.problem !== null && (
                  <Alert color="red" variant="light" role="alert">
                    {adding.problem}
                  </Alert>
                )}
              </>
            }
          >
            {!isNamed && (
              <Text size="xs" c="dimmed">
                {t("toPlan.planNeeded")}
              </Text>
            )}
            <Button variant="default" onClick={onClose} disabled={adding.pending}>
              {tCommon("actions.cancel")}
            </Button>
            <Button type="submit" loading={adding.pending} disabled={!isNamed}>
              {t("toPlan.add")}
            </Button>
          </DialogFooter>
        </Stack>
      </form>
    </Dialog>
  );
};
