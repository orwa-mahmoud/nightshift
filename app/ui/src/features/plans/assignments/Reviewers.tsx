import type { Agreement } from "@contracts/plans";
import { AGREEMENTS, PLAN_PLACES, REVIEW_CHOICES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useListFocus } from "@shared/hooks/use-list-focus";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "../action-keys";
import { AddAgent } from "./AddAgent";
import { AssignmentRow, AssignmentSummary } from "./AssignmentRow";
import { usePlanInHand } from "./context";
import { numbered } from "./Fallbacks";
import { reviewersNamed, reviewersOf } from "./lines";
import { useLine } from "./use-line";
import { useAgentWords } from "./use-words";
import { WaysToDecide } from "./WaysToDecide";

/** How the several Reviewers of an item, or of every item, agree. */
const HowTheyAgree = ({ item }: Readonly<{ item: number | null }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan } = usePlanInHand();
  const ofItem = plan.items.find(({ number }) => number === item);
  const { send, pending, problem } = useActionClick(ofItem === undefined ? PLAN_ACTIONS.roles : PLAN_ACTIONS.assign);
  const said = ofItem?.reviewing ?? plan.roles.reviewing ?? AGREEMENTS.coordinator;
  const isRead = typeof said === "string";
  const pick = (reviewing: Agreement) => { send({ projectId, planKey: plan.key, ...(ofItem === undefined ? {} : { item: ofItem.id ?? ofItem.number }), reviewing }); };
  return (
    <>
      <WaysToDecide
        label={t("reviewers.agree.label")}
        ways={Object.values(AGREEMENTS).map((way) => ({ value: way, name: t(`reviewers.agree.${way}.name`), says: t(`reviewers.agree.${way}.says`), disabled: false }))}
        value={isRead ? said : null}
        error={isRead ? undefined : t("reviewers.agree.unknown", { words: said.unread.words })}
        onChange={pick}
        disabled={pending}
      />
      {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
    </>
  );
};

/**
 * Who reviews an item, or every item that names nobody: nobody, one agent, or several and how they
 * agree. An item that names none shows the plan's.
 */
export const Reviewers = ({ item, openAsk }: Readonly<{ item: number | null; openAsk?: number | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan, choices } = usePlanInHand();
  const { write, pending, problem } = useLine(projectId, plan);
  const { list, askFocus } = useListFocus(pending);
  const words = useAgentWords(projectId);
  const ofItem = plan.items.find(({ number }) => number === item);
  const said = (ofItem ?? plan.roles).review;
  const own = reviewersNamed(said);
  const all = reviewersOf(plan, item);
  const several = all.length > 1;
  const at = (entry: number) => ({ place: PLAN_PLACES.reviewer, item, entry }) as const;
  // An item takes the plan's Reviewers whole, or names its own.
  const areThePlans = said.length === 0 && several;
  const rows = own.length === 0 ? [null] : own;
  return (
    <Stack gap="xs" ref={list} tabIndex={-1} role="group" aria-label={t("reviewers.label")} data-testid="reviewers">
      {areThePlans ? (
        <Stack gap={4} data-testid="plans-reviewers">
          {numbered(all).map(({ key, said: named, entry }) => (
            <Group key={key} gap={6}>
              <Text size="xs" c="dimmed">{words.role(at(entry), true)}:</Text>
              <AssignmentSummary line={at(entry)} said={named} />
            </Group>
          ))}
          <Text size="xs" c="dimmed">{t("reviewers.fromPlan")}</Text>
        </Stack>
      ) : numbered(rows).map(({ key, entry }) => (
        <AssignmentRow
          key={key}
          line={at(entry)}
          label={words.role(at(entry), several)}
          offersNobody={!several}
          {...(several ? { onRemove: () => { askFocus(); write(at(entry), null); } } : {})}
          {...(openAsk === undefined || entry > 1 ? {} : { openAsk })}
        />
      ))}
      {all.length > 0 && (
        <Stack gap="xs" align="flex-start">
          <AddAgent label={t(areThePlans ? "reviewers.addOwn" : "reviewers.add")} choices={choices.reviewer} disabled={pending} onAdd={(agent) => { write(at(own.length + 1), agent); }} />
          {areThePlans && <Button size="compact-xs" variant="subtle" disabled={pending} onClick={() => { write(at(1), REVIEW_CHOICES.none); }}>{t("reviewNone")}</Button>}
        </Stack>
      )}
      {several && <HowTheyAgree item={item} />}
      {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
    </Stack>
  );
};
