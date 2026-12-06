import { Button, Group, Modal, Text } from "@mantine/core";
import type { Blocker } from "react-router";
import { useTranslation } from "react-i18next";

/** Asks before a held navigation discards unsaved changes. */
export const UnsavedChangesPrompt = ({ blocker }: Readonly<{ blocker: Blocker }>) => {
  const { t } = useTranslation();
  if (blocker.state !== "blocked") return null;
  return (
    <Modal opened onClose={() => { blocker.reset(); }} title={t("unsaved.title")} centered>
      <Text size="sm">{t("unsaved.body")}</Text>
      <Group justify="flex-end" mt="md">
        <Button variant="default" onClick={() => { blocker.reset(); }}>
          {t("actions.stay")}
        </Button>
        <Button color="red" onClick={() => { blocker.proceed(); }}>
          {t("actions.leave")}
        </Button>
      </Group>
    </Modal>
  );
};
