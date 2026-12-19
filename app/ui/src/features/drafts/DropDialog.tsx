import type { Draft } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, Stack, Text, Textarea } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { DRAFT_ACTIONS } from "./DraftActions";

/** Drops a draft, with the reason the person gives; its file stays, and it can come back. */
export const DropDialog = ({ projectId, draft, onClose }: Readonly<{ projectId: string; draft: Draft; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const { t: tCommon } = useTranslation();
  const [reason, setReason] = useState("");
  const dropping = useActionClick(DRAFT_ACTIONS.move, onClose);
  return (
    <Dialog opened onClose={onClose} title={t("drop.title")} radius="lg">
      <Stack gap="md">
        <Text size="sm" fw={600}>
          {draft.title}
        </Text>
        <Text size="sm">{t("drop.keeps")}</Text>
        <Textarea label={t("drop.reason")} value={reason} onChange={(event) => { setReason(event.currentTarget.value); }} autosize minRows={1} data-autofocus />
        {dropping.problem !== null && (
          <Alert color="red" variant="light" role="alert">
            {dropping.problem}
          </Alert>
        )}
        <Group justify="flex-end" gap="xs">
          <Button variant="default" onClick={onClose} disabled={dropping.pending}>
            {tCommon("actions.cancel")}
          </Button>
          <Button loading={dropping.pending} onClick={() => { dropping.send({ projectId, draftId: draft.id, move: "drop", reason: reason.replace(/\s+/g, " ").trim() }); }}>
            {t("actions.drop")}
          </Button>
        </Group>
      </Stack>
    </Dialog>
  );
};
