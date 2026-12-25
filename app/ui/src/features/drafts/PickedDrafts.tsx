import type { Draft } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Text } from "@mantine/core";
import { IconArchive, IconClipboardPlus } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";

/** What can be done with the chosen drafts together. Its room is kept while none is chosen, so choosing one never moves the list under the pointer. */
export const PickedDrafts = ({ drafts, onClear, onDrop, onPlan }: Readonly<{ drafts: readonly Draft[]; onClear: () => void; onDrop: () => void; onPlan: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  return (
    <Group justify="flex-end" gap="xs" mih={32}>
      {drafts.length > 0 && (
        <Group gap="xs" data-testid="picked">
          <Text size="sm">{t("pick.count", { number: drafts.length })}</Text>
          <Button size="compact-sm" variant="subtle" onClick={onClear}>
            {t("pick.clear")}
          </Button>
          <Button size="compact-sm" variant="light" leftSection={<IconArchive size={14} />} onClick={onDrop}>
            {t("actions.drop")}
          </Button>
          <Button size="compact-sm" leftSection={<IconClipboardPlus size={14} />} onClick={onPlan}>
            {t("actions.toPlan")}
          </Button>
        </Group>
      )}
    </Group>
  );
};
