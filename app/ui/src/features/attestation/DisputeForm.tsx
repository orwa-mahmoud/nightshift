import type { ActionDispute, VerifiedAction } from "@contracts/attestation";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text, Textarea } from "@mantine/core";
import { useActionName } from "@shared/attestation/action-names";
import { Dialog } from "@shared/ui/Dialog";
import { ApiError } from "@shared/api/client";
import { StateView } from "@shared/ui/StateView";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { type SyntheticEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import { refreshAttestation, sendDispute } from "./api";

/** The person's own dispute: sent with their header, then everything is read again; the original stays. */
export const usePersonDispute = (projectId: string) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (dispute: ActionDispute) => sendDispute(projectId, dispute, true),
    onSuccess: () => refreshAttestation(queryClient, projectId),
  });
};

/** What a failed call shows: the server's reason when it gave one, else the words for its code; never a route or a status. */
export const useProblemOf = () => {
  const { t: tCommon } = useTranslation();
  return (error: Error | null): string | null => {
    if (error === null) return null;
    return error instanceof ApiError ? (error.detail ?? tCommon(`errors.${error.code}`)) : tCommon("errors.internal");
  };
};

/** Asks why, then records the dispute; nothing is sent until the person presses the button. */
export const DisputeForm = ({ projectId, action, onClose }: Readonly<{ projectId: string; action: VerifiedAction | null; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const { t: tCommon } = useTranslation();
  const nameOf = useActionName();
  const dispute = usePersonDispute(projectId);
  const problemOf = useProblemOf();
  const [reason, setReason] = useState("");
  const [tried, setTried] = useState(false);
  const { setTyped, done, close, question } = useUnsaved(() => {
    setReason("");
    setTried(false);
    dispute.reset();
    onClose();
  });
  const isEmpty = reason.trim() === "";
  const problem = problemOf(dispute.error);
  const send = (event: SyntheticEvent) => {
    event.preventDefault();
    setTried(true);
    if (action === null || isEmpty || dispute.isPending) return;
    dispute.mutate({ actionId: action.payload.actionId, reason: reason.trim() }, { onSuccess: done });
  };
  return (
    <>
      <Dialog opened={action !== null} onClose={close} title={t("disputeForm.title")}>
        {action !== null && (
          <form onSubmit={send} noValidate data-testid="dispute-form">
            <Stack gap="sm">
              <Text size="sm">{t("disputeForm.body")}</Text>
              <Text size="xs" c="dimmed">
                {t("action.outcome", { action: nameOf(action.payload.action), outcome: action.payload.outcome })}
              </Text>
              <Textarea
                data-autofocus
                label={t("disputeForm.reason")}
                value={reason}
                onChange={(event) => {
                  const said = event.currentTarget.value;
                  setReason(said);
                  setTyped(said.trim() !== "");
                }}
                error={tried && isEmpty && t("disputeForm.reasonNeeded")}
                autosize
                minRows={3}
                required
              />
              {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
              <Group justify="flex-end">
                <Button variant="default" onClick={close} disabled={dispute.isPending}>
                  {tCommon("actions.cancel")}
                </Button>
                <Button type="submit" color="red" loading={dispute.isPending}>
                  {t("disputeForm.send")}
                </Button>
              </Group>
            </Stack>
          </form>
        )}
      </Dialog>
      {question}
    </>
  );
};
