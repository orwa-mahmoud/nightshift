import type { ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Alert, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { IconMoonStars } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";

/** That the shift's conversation stopped, was brought back in the background and is at work there, though the agent's own window may still show where it stopped. */
export const BroughtBack = ({ shift }: Readonly<{ shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  if (shift.broughtBack === undefined) return null;
  return (
    <Alert color="blue" variant="light" icon={<IconMoonStars size={18} />} title={t("broughtBack.title")} data-testid="brought-back">
      <Text size="sm">{t("broughtBack.since", { when: format.dateTime(shift.broughtBack) })}</Text>
      <Text size="sm">{t("broughtBack.writing")}</Text>
    </Alert>
  );
};
