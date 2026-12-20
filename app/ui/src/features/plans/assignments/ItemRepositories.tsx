import type { PlanItem } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Checkbox, Group, Stack, Text } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { StateView } from "@shared/ui/StateView";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "../action-keys";
import { usePlanInHand } from "./context";

/** The repositories one item works in, of those the project works in; all of them until it is narrowed. */
export const ItemRepositories = ({ item }: Readonly<{ item: PlanItem }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const { projectId, plan } = usePlanInHand();
  const saving = useActionClick(PLAN_ACTIONS.repositories);
  const [changing, setChanging] = useState(false);
  const chosen = item.repositories ?? plan.repositories;
  const unknown = chosen.filter((name) => !plan.repositories.includes(name));
  const save = (names: readonly string[]) => {
    const kept = plan.repositories.filter((name) => names.includes(name));
    if (kept.length === 0) return;
    // All of them is what an item works in with no line of its own.
    saving.send({ projectId, planKey: plan.key, item: item.id ?? item.number, names: kept.length === plan.repositories.length ? [] : kept });
  };
  return (
    <Stack gap={6} data-testid="item-repositories">
      <Group justify="space-between" align="center" wrap="nowrap" gap="sm">
        <Text size="xs">
          <Text span size="xs" c="dimmed">{t("repositories.label")}:</Text> {item.repositories === null ? t("repositories.all") : <bdi>{chosen.join(", ")}</bdi>}
        </Text>
        <Button size="compact-xs" variant="subtle" style={{ flex: "none" }} aria-expanded={changing} aria-label={`${changing ? tCommon("actions.close") : t("changeRoles")}: ${t("repositories.of", { title: item.title })}`} onClick={() => { setChanging(!changing); }}>
          {changing ? tCommon("actions.close") : t("changeRoles")}
        </Button>
      </Group>
      {unknown.length > 0 && <Text size="xs" c="orange" role="status">{t("repositories.unknown", { names: unknown.join(", ") })}</Text>}
      {changing && (
        <Checkbox.Group aria-label={t("repositories.of", { title: item.title })} value={[...chosen]} onChange={save}>
          <Group gap="md">
            {plan.repositories.map((name) => (
              <Checkbox key={name} size="xs" value={name} label={name} disabled={saving.pending || (chosen.length === 1 && chosen[0] === name)} />
            ))}
          </Group>
        </Checkbox.Group>
      )}
      {saving.problem !== null && <StateView state={{ kind: "failed", message: saving.problem }} />}
    </Stack>
  );
};
