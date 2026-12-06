import type { AppEvent } from "@contracts/events";
import { EVENT_TYPES } from "@contracts/events";
import { CHAT_PATHS } from "@contracts/chat";
import { sendJson } from "@shared/api/client";
import { reportError } from "@shared/api/report-error";
import { useAppEvents } from "@shared/api/use-app-events";
import { useCatalog } from "@shared/catalog/context";
import { useCallback, useEffect, useRef } from "react";

/** One id per open screen, so the server can send an agent's call to exactly one of them. */
const SCREEN_ID = crypto.randomUUID();
const REPORT_DELAY_MS = 200;

/**
 * Connects this screen's catalog to agents outside it: reports what it offers whenever that changes,
 * runs the calls the server forwards to it, and posts each receipt back.
 */
export const CatalogBridge = () => {
  const catalog = useCatalog();
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  useEffect(() => {
    const report = (): void => {
      clearTimeout(timer.current);
      timer.current = setTimeout(() => {
        const descriptors = catalog.list().flatMap((entry) => catalog.describe(entry.key) ?? []);
        sendJson(CHAT_PATHS.catalogEntries, "PUT", { screenId: SCREEN_ID, descriptors }).catch((error: unknown) =>
          reportError(error, "catalog:report"),
        );
      }, REPORT_DELAY_MS);
    };
    report();
    const unsubscribe = catalog.subscribe(report);
    window.addEventListener("focus", report);
    return () => {
      unsubscribe();
      window.removeEventListener("focus", report);
      clearTimeout(timer.current);
    };
  }, [catalog]);

  const onEvent = useCallback(
    (event: AppEvent) => {
      if (event.type !== EVENT_TYPES.catalogCall || event.screenId !== SCREEN_ID) return;
      // A forwarded call comes from an agent, so it always goes through approval.
      catalog
        .execute({ ...event.call, byPerson: false })
        .then((receipt) => sendJson(CHAT_PATHS.catalogReceipts, "POST", { callId: event.callId, receipt }))
        .catch((error: unknown) => reportError(error, `catalog:${event.call.key}`));
    },
    [catalog],
  );
  useAppEvents(onEvent);
  return null;
};
