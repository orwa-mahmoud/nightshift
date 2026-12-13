import { NAMESPACES } from "@core/constants";
import { Button, Code, getDefaultZIndex, Group, Modal, Stack, Text } from "@mantine/core";
import { reportError } from "@shared/api/report-error";
import { APPROVAL_MODES } from "@shared/catalog/catalog";
import { useCatalog, usePendingApprovals } from "@shared/catalog/context";
import { OnBehalfLines } from "@shared/delegation/OnBehalf";
import { useTranslation } from "react-i18next";

/**
 * Asks the person about each held call, one at a time, before it runs: an agent's call to allow or
 * decline, or a draft the delegations allow it only to prepare, which runs once the person sends it.
 * Each names who stands behind it.
 */
export const ApprovalPrompt = () => {
  const { t } = useTranslation();
  const { t: tDelegation } = useTranslation(NAMESPACES.delegation);
  const catalog = useCatalog();
  const pending = usePendingApprovals();
  const first = pending[0];
  if (first === undefined) return null;
  const draft = first.mode === APPROVAL_MODES.draft;
  const decide = (approved: boolean): void => {
    catalog.decide(first.call.idempotencyKey, approved).catch((error: unknown) => { reportError(error, `approval:${first.call.key}`); });
  };
  return (
    // Above every drawer and dialog a screen may have open, so an agent's request can always be answered.
    <Modal opened onClose={() => { decide(false); }} title={draft ? tDelegation("draft.title") : t("approval.title")} centered zIndex={getDefaultZIndex("max")}>
      <Stack gap="sm" data-testid="approval" data-mode={first.mode}>
        <Text size="sm">{draft ? tDelegation("draft.body") : t("approval.body")}</Text>
        <Text size="sm" fw={600}>
          {first.descriptor.description}
        </Text>
        <Code block dir="ltr">
          {JSON.stringify(first.call.args, null, 2)}
        </Code>
        {first.origin !== null && <OnBehalfLines onBehalf={first.origin.onBehalf} />}
        <Group justify="flex-end">
          <Button variant="default" onClick={() => { decide(false); }}>
            {draft ? tDelegation("draft.discard") : t("approval.decline")}
          </Button>
          <Button onClick={() => { decide(true); }}>{draft ? tDelegation("draft.send") : t("approval.approve")}</Button>
        </Group>
      </Stack>
    </Modal>
  );
};
