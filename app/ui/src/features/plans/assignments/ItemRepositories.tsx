import type { Plan, PlanItem } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Checkbox, Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { useActionClick } from "@shared/catalog/use-action-click";
import { StateView } from "@shared/ui/StateView";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "../action-keys";
import { usePlanInHand } from "./context";
import { plainWords } from "@shared/markdown/parse";

/** The names an item's line gives that are none of the project's repositories; none in a project that holds only one. */
export const unknownRepositories = (plan: Plan, item: PlanItem): readonly string[] => (plan.repositories.length === 0 ? [] : (item.repositories ?? []).filter((name) => !plan.repositories.includes(name)));

/** The repositories one item works in, of those the project works in; all of them until it is narrowed. */
export const ItemRepositories = ({ item, openAsk }: Readonly<{ item: PlanItem; /** Grows each time something elsewhere asks to change them. */ openAsk?: number | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const { projectId, plan } = usePlanInHand();
  const saving = useActionClick(PLAN_ACTIONS.repositories);
  const [changing, setChanging] = useState(false);
  const [answered, setAnswered] = useState<number | undefined>(undefined);
  if (openAsk !== answered) {
    setAnswered(openAsk);
    if (openAsk !== undefined) setChanging(true);
  }
  const chosen = item.repositories ?? plan.repositories;
  const unknown = unknownRepositories(plan, item);
  const save = (names: readonly string[]) => {
    // In the order the line has them, a new one last.
    const kept = [...chosen.filter((name) => names.includes(name)), ...names.filter((name) => !chosen.includes(name))];
    // All of them is what an item works in with no line of its own.
    const isAll = kept.length === plan.repositories.length && kept.every((name) => plan.repositories.includes(name));
    saving.send({ projectId, planKey: plan.key, item: item.id ?? item.number, names: isAll ? [] : kept });
  };
  return (
    <Stack gap={6} data-testid="item-repositories">
      <Group justify="space-between" align="center" wrap="nowrap" gap="sm">
        <Text size="xs">
          <Text span size="xs" c="dimmed">{t("repositories.label")}:</Text> {item.repositories === null ? t("repositories.all") : <bdi>{format.names(chosen)}</bdi>}
        </Text>
        <Button size="compact-xs" variant="subtle" style={{ flex: "none" }} aria-expanded={changing} aria-label={`${changing ? tCommon("actions.close") : t("changeRoles")}: ${t("repositories.of", { title: plainWords(item.title) })}`} onClick={() => { setChanging(!changing); }}>
          {changing ? tCommon("actions.close") : t("changeRoles")}
        </Button>
      </Group>
      {unknown.length > 0 && <Text size="xs" c="orange" role="status">{t("repositories.unknown", { names: format.names(unknown) })}</Text>}
      {changing && chosen.length === 1 && <Text size="xs" c="dimmed">{t("repositories.last")}</Text>}
      {changing && (
        <Checkbox.Group aria-label={t("repositories.of", { title: plainWords(item.title) })} value={[...chosen]} onChange={save}>
          <Group gap="md">
            {[...plan.repositories, ...unknown].map((name) => (
              <Checkbox key={name} size="xs" value={name} label={unknown.includes(name) ? t("repositories.notHere", { name }) : name} disabled={saving.pending || (chosen.length === 1 && chosen[0] === name)} />
            ))}
          </Group>
        </Checkbox.Group>
      )}
      {saving.problem !== null && <StateView state={{ kind: "failed", message: saving.problem }} />}
    </Stack>
  );
};
