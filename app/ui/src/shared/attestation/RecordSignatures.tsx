import type { Verification } from "@contracts/attestation";
import { VERIFICATIONS } from "@contracts/attestation";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, Text, Tooltip } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { actionsOn, countsOf, useVerification, VERIFICATION_COLOURS } from "./verification";

/**
 * What verification says of the actions on one record, by classification, beside the record
 * itself. A record no action names shows nothing; a signature never claims the record is complete.
 */
export const RecordSignatures = ({ projectId, targets }: Readonly<{ projectId: string; targets: readonly string[] }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const verification = useVerification(projectId);
  const actions = actionsOn(verification.data?.actions ?? [], targets);
  if (actions.length === 0) return null;
  const counts = countsOf(actions);
  const shown = VERIFICATIONS.filter((state: Verification) => counts[state] > 0);
  return (
    <Group gap={4} wrap="wrap" data-testid="record-signatures">
      <Text size="xs" c="dimmed">
        {t("onRecord")}
      </Text>
      {shown.map((state) => (
        <Tooltip key={state} label={t(`verifications.${state}.hint`)} multiline maw={320}>
          <Badge size="sm" variant="light" color={VERIFICATION_COLOURS[state]} tt="none" data-verification={state}>
            {t("onRecordCount", { name: t(`verifications.${state}.name`), count: counts[state] })}
          </Badge>
        </Tooltip>
      ))}
    </Group>
  );
};
