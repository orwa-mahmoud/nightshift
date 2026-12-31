import type { ReviewLimits } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Group, Input, Stack, Text } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { isWholeWithin } from "@shared/hooks/use-saved-number";
import { TypedField } from "@shared/settings/fields/TypedField";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { useListInHand } from "./context";
import { useRolesOf } from "./use-roles-of";

/** The fewest rounds a limit can allow. */
const FEWEST = 1;
const isRound = isWholeWithin(FEWEST);
const NO_LIMITS: ReviewLimits = { soft: null, hard: null };
const roundsOf = (typed: string): number | null => (typed === "" ? null : Number(typed));

/** The most rounds of review of an item, or of every item, and what a Reviewer is told once they run out. */
export const RoundLimits = ({ item }: Readonly<{ item: number | null }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { plan } = useListInHand();
  const { ofItem, action, target } = useRolesOf(item);
  const { send, pending, problem } = useActionClick(action);
  const said = ofItem?.reviewRounds ?? plan.roles.reviewRounds ?? NO_LIMITS;
  const isRead = !("unread" in said);
  const limits = isRead ? said : NO_LIMITS;
  const message = ofItem?.reviewMessage ?? plan.roles.reviewMessage ?? "";
  const isThePlans = ofItem?.reviewRounds === null && plan.roles.reviewRounds !== null;
  const field = (name: keyof ReviewLimits) => {
    const label = t(`reviewers.limits.${name}`);
    const changed = (typed: string): ReviewLimits => ({ ...limits, [name]: roundsOf(typed) });
    const check = (typed: string): string | null => {
      const { soft, hard } = changed(typed);
      if (typed !== "" && !isRound(roundsOf(typed))) return t("reviewers.limits.wrong");
      return soft !== null && hard !== null && soft >= hard ? t("reviewers.limits.order") : null;
    };
    const save = (typed: string) => {
      const next = changed(typed);
      send({ ...target, reviewRounds: next.soft === null && next.hard === null ? null : next });
    };
    return (
      <Input.Wrapper size="xs" label={label} description={t(`reviewers.limits.${name}Says`)} labelElement="div">
        <TypedField label={label} number width={260} start={String(limits[name] ?? "")} disabled={pending} check={check} onSave={save} />
      </Input.Wrapper>
    );
  };
  return (
    <Stack gap="xs" role="group" aria-label={t("reviewers.limits.label")} data-testid="round-limits">
      <Text size="xs" fw={600}>{t("reviewers.limits.label")}</Text>
      <Text size="xs" c="dimmed">{t(isThePlans ? "reviewers.limits.fromPlan" : "reviewers.limits.says")}</Text>
      {!isRead && <Text size="xs" c="red">{t("reviewers.limits.unknown", { words: said.unread.words })}</Text>}
      <Group gap="md" align="flex-start">
        {field("soft")}
        {field("hard")}
      </Group>
      {limits.soft !== null && (
        <Input.Wrapper size="xs" label={t("reviewers.limits.message")} description={t("reviewers.limits.messageSays")} labelElement="div">
          <TypedField label={t("reviewers.limits.message")} long width="100%" start={message} disabled={pending} check={() => null} onSave={(typed) => { send({ ...target, reviewMessage: typed.trim() === "" ? null : typed }); }} />
        </Input.Wrapper>
      )}
      {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
    </Stack>
  );
};
