import type { ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Alert, Stack, Text } from "@mantine/core";
import { ResetShift } from "@shared/shifts/ResetShift";
import { useTranslation } from "react-i18next";

/** A shift whose runtime state is damaged: what that means, and Reset. Nothing for any other shift. */
export const DamagedShift = ({ projectId, shift }: Readonly<{ projectId: string; shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (shift.damaged !== true) return null;
  return (
    <Alert color="red" variant="light" title={t("reset.damaged")} data-testid="damaged-shift">
      <Stack gap="xs">
        <Text size="sm">{t("reset.about")}</Text>
        <ResetShift projectId={projectId} shift={shift.id} />
      </Stack>
    </Alert>
  );
};
