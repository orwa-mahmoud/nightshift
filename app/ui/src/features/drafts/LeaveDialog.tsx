import type { Draft } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Stack, Text, Textarea } from "@mantine/core";
import type { useActionClick } from "@shared/catalog/use-action-click";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { plainWords } from "@shared/markdown/parse";

interface LeaveDialogProps {
  readonly title: string;
  /** What becomes of the drafts, and whether they can come back. */
  readonly about: string;
  readonly confirm: string;
  readonly drafts: readonly Draft[];
  readonly leaving: Pick<ReturnType<typeof useActionClick>, "pending" | "problem">;
  readonly onConfirm: (reason: string) => void;
  readonly onClose: () => void;
}

/** Asks before drafts leave the list, naming each, with room for the reason. */
export const LeaveDialog = ({ title, about, confirm, drafts, leaving, onConfirm, onClose }: LeaveDialogProps) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const { t: tCommon } = useTranslation();
  const [reason, setReason] = useState("");
  return (
    <Dialog opened onClose={onClose} title={title} radius="lg">
      <Stack gap="md">
        <Stack gap={4} mah={160} style={{ overflow: "auto" }}>
          {drafts.map((draft) => <Text key={draft.id} size="sm" fw={600} dir="auto">{plainWords(draft.title)}</Text>)}
        </Stack>
        <Text size="sm">{about}</Text>
        <Textarea label={t("leave.reason")} value={reason} onChange={(event) => { setReason(event.currentTarget.value); }} readOnly={leaving.pending} dir="auto" autosize minRows={1} data-autofocus />
        <DialogFooter
          note={
            <>
              {leaving.problem !== null && (
                <Alert color="red" variant="light" role="alert">
                  {leaving.problem}
                </Alert>
              )}
            </>
          }
        >
          <Button variant="default" onClick={onClose} disabled={leaving.pending}>
            {tCommon("actions.cancel")}
          </Button>
          <Button loading={leaving.pending} onClick={() => { onConfirm(reason.replace(/\s+/g, " ").trim()); }}>
            {confirm}
          </Button>
        </DialogFooter>
      </Stack>
    </Dialog>
  );
};
