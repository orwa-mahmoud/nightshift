import { ALERT_KINDS, type ControlAlert } from "@contracts/alerts";
import { NAMESPACES } from "@core/constants";
import { useFormat } from "@shared/format";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";

/** What an alert says, in one short line. */
export const useAlertLine = () => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const format = useFormat();
  return useCallback(
    ({ kind, bytes, count, after }: ControlAlert): string => {
      const many = { count, shown: format.number(count) };
      switch (kind) {
        case ALERT_KINDS.largeConversation:
          return t("alerts.line.largeConversation", { ...many, size: format.bytes(bytes) });
        case ALERT_KINDS.unusedConversations:
          return t("alerts.line.unusedConversations", { ...many, size: format.bytes(bytes), after: format.amount(after ?? 0, "day") });
        case ALERT_KINDS.allSessions:
          return t("alerts.line.allSessions", { size: format.bytes(bytes) });
        case ALERT_KINDS.lowDisk:
          return t("alerts.line.lowDisk", { size: format.bytes(bytes) });
        case ALERT_KINDS.leftProcess:
          return t("alerts.line.leftProcess", { ...many, size: format.memory(bytes) });
        case ALERT_KINDS.idleAgent:
          return t("alerts.line.idleAgent", { ...many, size: format.memory(bytes), after: format.amount(after ?? 0, "hour") });
      }
    },
    [t, format],
  );
};
