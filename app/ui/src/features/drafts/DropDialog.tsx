import type { Draft } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, Stack, Text, Textarea } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { DRAFT_ACTIONS } from "./DraftActions";

/** Drops one draft or several together, with the reason the person gives; the files stay, and each can come back. */
export const DropDialog = ({ projectId, drafts, onClose, onDone }: Readonly<{ projectId: string; drafts: readonly Draft[]; onClose: () => void; onDone: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const { t: tCommon } = useTranslation();
  const [reason, setReason] = useState("");
  const dropping = useActionClick(DRAFT_ACTIONS.dropMany, () => {
    onDone();
    onClose();
  });
  return (
    <Dialog opened onClose={onClose} title={drafts.length === 1 ? t("drop.title") : t("drop.titleMany", { number: drafts.length })} radius="lg">
      <Stack gap="md">
        <Stack gap={4} mah={160} style={{ overflow: "auto" }}>
          {drafts.map((draft) => <Text key={draft.id} size="sm" fw={600} dir="auto">{draft.title}</Text>)}
        </Stack>
        <Text size="sm">{t(drafts.length === 1 ? "drop.keeps" : "drop.keepsMany")}</Text>
        <Textarea label={t("drop.reason")} value={reason} onChange={(event) => { setReason(event.currentTarget.value); }} dir="auto" autosize minRows={1} data-autofocus />
        {dropping.problem !== null && (
          <Alert color="red" variant="light" role="alert">
            {dropping.problem}
          </Alert>
        )}
        <Group justify="flex-end" gap="xs">
          <Button variant="default" onClick={onClose} disabled={dropping.pending}>
            {tCommon("actions.cancel")}
          </Button>
          <Button loading={dropping.pending} onClick={() => { dropping.send({ projectId, draftIds: drafts.map((draft) => draft.id), reason: reason.replace(/\s+/g, " ").trim() }); }}>
            {t("actions.drop")}
          </Button>
        </Group>
      </Stack>
    </Dialog>
  );
};
