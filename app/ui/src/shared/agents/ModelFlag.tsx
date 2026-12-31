import type { Seat } from "@contracts/agents";
import { Text } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { CHOSEN_FLAGS } from "./model-choices";
import { useAgentTitle } from "./use-agents";
import { useSeatFlags } from "./use-seat-flags";

/**
 * What needs saying about a model that is already chosen somewhere: the person turned it off, so
 * another should be picked, or the agent no longer lists it, so it is kept and may not run.
 * Nothing for a model in good standing.
 */
export const ModelFlag = ({ seat }: Readonly<{ seat: Seat | null | undefined }>) => {
  const { t } = useTranslation();
  const title = useAgentTitle();
  const [flag] = useSeatFlags([seat]);
  if (flag == null || seat == null) return null;
  return (
    <Text size="xs" c="orange" role="status" data-testid="model-flag" data-flag={flag}>
      {flag === CHOSEN_FLAGS.disabled ? t("models.flagDisabled", { model: seat.model ?? "" }) : t("models.flagUnreported", { model: seat.model ?? "", agent: title(seat.host) })}
    </Text>
  );
};
