import { ALERT_LEVELS } from "@contracts/alerts";
import { NAMESPACES } from "@core/constants";
import { canNotify, notify } from "@shared/notify";
import { useAlertSettings } from "@shared/settings/use-settings";
import { Suspense, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { useAlerts } from "./api";
import { useAlertLine } from "./words";

const GRANTED = "granted" satisfies NotificationPermission;

const Telling = () => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const line = useAlertLine();
  const { data } = useAlerts();
  /** How many things of each kind had passed the warning at the last look; null before the first, whose warnings are not new. */
  const before = useRef<ReadonlyMap<string, number> | null>(null);
  useEffect(() => {
    if (data == null) return;
    const known = before.current;
    before.current = new Map(data.alerts.map(({ kind, warned }) => [kind, warned]));
    if (known === null || document.hasFocus() || !canNotify() || Notification.permission !== GRANTED) return;
    for (const alert of data.alerts) {
      const isNew = alert.level === ALERT_LEVELS.warning && alert.warned > (known.get(alert.kind) ?? 0);
      if (isNew) notify(t("alerts.notification"), { body: line(alert), tag: alert.kind }, "alert.notification");
    }
    // Only a new look can bring a new warning.
  }, [data]);
  return null;
};

/** Tells a new warning by the browser's own notification while the app is not in front, once the person switched that on. */
export const AlertNotices = () => (useAlertSettings().notify ? <Suspense fallback={null}><Telling /></Suspense> : null);
