import type { Plan, PlanItem } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Checkbox, Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { useActionClick } from "@shared/catalog/use-action-click";
import { StateView } from "@shared/ui/StateView";
import { IconFolders } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "../action-keys";
import { ItemLine } from "@shared/items/ItemLine";
import { usePlanInHand } from "./context";
import { plainWords } from "@shared/markdown/parse";

/** The names an item's line gives that are none of the project's repositories; none in a project that holds only one. */
export const unknownRepositories = (plan: Plan, item: PlanItem): readonly string[] => (plan.repositories.length === 0 ? [] : (item.repositories ?? []).filter((name) => !plan.repositories.includes(name)));

/** The repositories one item works in, of those the project works in; all of them until it is narrowed. */
export const ItemRepositories = ({ item, opened, onOpen }: Readonly<{ item: PlanItem; opened: boolean; onOpen: (opened: boolean) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const { projectId, plan } = usePlanInHand();
  const saving = useActionClick(PLAN_ACTIONS.repositories);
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
    <ItemLine
      icon={IconFolders}
      label={t("repositories.label")}
      about={plainWords(item.title)}
      part="repositories"
      opened={opened}
      onOpen={onOpen}
      says={
        <>
          <Text size="sm">{item.repositories === null ? t("repositories.all") : <bdi>{format.names(chosen)}</bdi>}</Text>
          {unknown.length > 0 && <Text size="xs" c="orange" role="status">{t("repositories.unknown", { names: format.names(unknown) })}</Text>}
        </>
      }
    >
      <Stack gap={6}>
        {chosen.length === 1 && <Text size="xs" c="dimmed">{t("repositories.last")}</Text>}
        <Checkbox.Group aria-label={t("repositories.of", { title: plainWords(item.title) })} value={[...chosen]} onChange={save}>
          <Group gap="md">
            {[...plan.repositories, ...unknown].map((name) => (
              <Checkbox key={name} size="xs" value={name} label={unknown.includes(name) ? t("repositories.notHere", { name }) : name} disabled={saving.pending || (chosen.length === 1 && chosen[0] === name)} />
            ))}
          </Group>
        </Checkbox.Group>
        {saving.problem !== null && <StateView state={{ kind: "failed", message: saving.problem }} />}
      </Stack>
    </ItemLine>
  );
};
