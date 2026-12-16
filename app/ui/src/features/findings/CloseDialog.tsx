import type { FindingDisposition, OpenFinding } from "@contracts/findings";
import { FINDING_DISPOSITIONS } from "@contracts/findings";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, Modal, Radio, Stack, Text, TextInput } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { InlineText } from "@shared/markdown/InlineText";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { FINDING_ACTIONS } from "./use-finding-actions";

/** Closes a finding: what became of it, each choice saying what it means, and the commit or the reason the log keeps. */
export const CloseDialog = ({ projectId, finding, onClose }: Readonly<{ projectId: string; finding: OpenFinding; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.findings);
  const { t: tCommon } = useTranslation();
  const [as, setAs] = useState<FindingDisposition>("fixed");
  const [note, setNote] = useState("");
  const closing = useActionClick(FINDING_ACTIONS.close, onClose);
  const missing = as !== "ignored" && note.trim() === "";
  return (
    <Modal opened onClose={onClose} title={t("close.title")} radius="lg">
      <form
        onSubmit={(event) => {
          event.preventDefault();
          closing.send({ projectId, findingId: finding.id, as, note: note.trim() });
        }}
      >
        <Stack gap="md" data-testid="close-finding">
          <Text size="sm" fw={600}>
            <bdi>
              <InlineText text={finding.title} />
            </bdi>
          </Text>
          <Radio.Group label={t("close.as")} value={as} onChange={(value) => { setAs(FINDING_DISPOSITIONS.find((each) => each === value) ?? "fixed"); }}>
            <Stack gap="xs" mt={6}>
              {FINDING_DISPOSITIONS.map((value) => (
                <Radio key={value} value={value} label={t(`disposition.${value}`)} description={t(`means.${value}`)} />
              ))}
            </Stack>
          </Radio.Group>
          <TextInput label={as === "fixed" ? t("close.commit") : t("close.why")} description={as === "ignored" ? t("close.optional") : undefined} value={note} onChange={(event) => { setNote(event.currentTarget.value); }} data-autofocus />
          {closing.problem !== null && (
            <Alert color="red" variant="light" role="alert">
              {closing.problem}
            </Alert>
          )}
          <Group justify="flex-end" gap="xs">
            <Button variant="default" onClick={onClose} disabled={closing.pending}>
              {tCommon("actions.cancel")}
            </Button>
            <Button type="submit" loading={closing.pending} disabled={missing}>
              {t("close.do")}
            </Button>
          </Group>
        </Stack>
      </form>
    </Modal>
  );
};
