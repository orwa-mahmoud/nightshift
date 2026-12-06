import { Button, Code, getDefaultZIndex, Group, Modal, Stack, Text } from "@mantine/core";
import { reportError } from "@shared/api/report-error";
import { useCatalog, usePendingApprovals } from "@shared/catalog/context";
import { useTranslation } from "react-i18next";

/** Asks the person about each held call, one at a time, before it runs. */
export const ApprovalPrompt = () => {
  const { t } = useTranslation();
  const catalog = useCatalog();
  const pending = usePendingApprovals();
  const first = pending[0];
  if (first === undefined) return null;
  const decide = (approved: boolean): void => {
    catalog.decide(first.call.idempotencyKey, approved).catch((error: unknown) => { reportError(error, `approval:${first.call.key}`); });
  };
  return (
    // Above every drawer and dialog a screen may have open, so an agent's request can always be answered.
    <Modal opened onClose={() => { decide(false); }} title={t("approval.title")} centered zIndex={getDefaultZIndex("max")}>
      <Stack gap="sm">
        <Text size="sm">{t("approval.body")}</Text>
        <Text size="sm" fw={600}>
          {first.descriptor.description}
        </Text>
        <Code block dir="ltr">
          {JSON.stringify(first.call.args, null, 2)}
        </Code>
        <Group justify="flex-end">
          <Button variant="default" onClick={() => { decide(false); }}>
            {t("approval.decline")}
          </Button>
          <Button onClick={() => { decide(true); }}>{t("approval.approve")}</Button>
        </Group>
      </Stack>
    </Modal>
  );
};
