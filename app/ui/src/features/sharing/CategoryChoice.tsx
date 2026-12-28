import { FOLLOW_CATEGORY, GIT_STATES, type SharingCategoryState, type SharingSetChoice, type SharingState } from "@contracts/sharing";
import { NAMESPACES } from "@core/constants";
import { Group, NativeSelect, Stack, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { ListRow, WrappedPath } from "@shared/ui/listed";
import { Fold, type Where } from "@shared/ui/parts";
import { CHOICES, PATH_CHOICES, type SharingSetting, shownChoice } from "./sharing-choices";

/** One category's choice, and, folded until a path has a choice of its own, each path it covers with Git's state and its choice. */
export const CategoryChoice = ({ category, state, draft, where, disabled, onChoose }: Readonly<{ category: SharingCategoryState; state: SharingState; draft: readonly SharingSetting[]; where: Where; disabled: boolean; onChoose: (target: string, choice: SharingSetChoice) => void }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const name = t(`sharing.categories.${category.category}`);
  // A place nothing is at yet is no file to share; one with a choice of its own still shows it.
  const held = category.paths.filter((path) => path.git !== GIT_STATES.absent || path.ownChoice);
  const label = (choice: SharingSetChoice) =>
    choice === FOLLOW_CATEGORY ? t("sharing.followsCategory", { choice: t(`sharing.choices.${category.choice}`) }) : t(`sharing.choices.${choice}`);
  const choiceSelect = (target: string, named: string, choices: readonly SharingSetChoice[]) => (
    <NativeSelect
      size="xs"
      style={{ flex: "none" }}
      aria-label={t("sharing.choiceFor", { name: named })}
      value={shownChoice(state, draft, target) ?? ""}
      disabled={disabled}
      data={choices.map((choice) => ({ value: choice, label: label(choice) }))}
      onChange={(event) => {
        const chosen = choices.find((choice) => choice === event.currentTarget.value);
        if (chosen !== undefined) onChoose(target, chosen);
      }}
    />
  );
  return (
    <ListRow testId="sharing-category">
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <Stack gap={2} miw={0}>
          <Text size="sm" fw={600}>
            {name}
          </Text>
          <Text size="xs" c="dimmed">
            {t(`sharing.holds.${category.category}`)}
          </Text>
        </Stack>
        {choiceSelect(category.category, name, CHOICES)}
      </Group>
      {held.length > 0 ? (
        <Fold title={t("sharing.files", { count: held.length })} startsOpen={held.some((path) => path.ownChoice)}>
          <Stack gap={6}>
            {held.map((path) => (
              <Group key={path.path} justify="space-between" gap="xs" wrap="nowrap" data-testid="sharing-path">
                <Group gap="xs" wrap="wrap" miw={0}>
                  <WrappedPath path={where(path.path)} />
                  <Text size="xs" c="dimmed" data-testid="sharing-git">
                    {t(`sharing.git.${path.git}`)}
                  </Text>
                </Group>
                {choiceSelect(path.path, where(path.path), PATH_CHOICES)}
              </Group>
            ))}
          </Stack>
        </Fold>
      ) : (
        <Text size="xs" c="dimmed">{t("sharing.noFiles")}</Text>
      )}
    </ListRow>
  );
};
