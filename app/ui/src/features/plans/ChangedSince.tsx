import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, ScrollArea, Stack, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";

/** Says that what is being edited changed in the meantime, shows what it says now beside the form, and lets the person pick. */
export const ChangedSince = ({ now, onTheirs, onMine }: Readonly<{ now: string; onTheirs: () => void; onMine: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <Alert color="yellow" variant="light" title={t("edit.changed.title")} data-testid="changed-since">
      <Stack gap="xs">
        <Text size="sm">{t("edit.changed.body")}</Text>
        <ScrollArea.Autosize mah={200}>
          <Text size="sm" dir="auto" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
            {now}
          </Text>
        </ScrollArea.Autosize>
        <Group gap="xs">
          <Button size="xs" variant="default" onClick={onTheirs}>
            {t("edit.changed.theirs")}
          </Button>
          <Button size="xs" variant="light" onClick={onMine}>
            {t("edit.changed.mine")}
          </Button>
        </Group>
      </Stack>
    </Alert>
  );
};
