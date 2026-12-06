import type { AppEvent } from "@contracts/events";
import { EVENT_TYPES } from "@contracts/events";
import { CHAT_PATHS } from "@contracts/chat";
import { sendJson } from "@shared/api/client";
import { reportError } from "@shared/api/report-error";
import { useAppEvents } from "@shared/api/use-app-events";
import type { ActionCatalog } from "@shared/catalog/catalog";
import { useCatalog } from "@shared/catalog/context";
import { useCallback, useEffect, useRef } from "react";

/** One id per open screen, so the server can send an agent's call to exactly one of them. */
const SCREEN_ID = crypto.randomUUID();
const REPORT_DELAY_MS = 200;

/** An agent changed what the screen shows: who, and where the person was before. */
export interface AgentMove {
  readonly by: { readonly sessionId: string; readonly title: string } | null;
  readonly previous: string;
}

/** Tells the server what this screen offers now. */
const reportCatalog = (catalog: ActionCatalog): void => {
  const descriptors = catalog.list().flatMap((entry) => catalog.describe(entry.key) ?? []);
  sendJson(CHAT_PATHS.catalogEntries, "PUT", { screenId: SCREEN_ID, descriptors }).catch((error: unknown) => { reportError(error, "catalog:report"); });
};

const placeNow = (): string => `${window.location.pathname}${window.location.search}`;

/**
 * Connects this screen's catalog to agents outside it: reports what it offers whenever that changes,
 * runs the calls the server forwards to it, posts each receipt back, and says when an agent's call
 * moved the screen.
 */
export const CatalogBridge = ({ onMoved }: Readonly<{ onMoved?: (move: AgentMove) => void }>) => {
  const catalog = useCatalog();
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  useEffect(() => {
    const report = (): void => {
      clearTimeout(timer.current);
      timer.current = setTimeout(() => { reportCatalog(catalog); }, REPORT_DELAY_MS);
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
      const previous = placeNow();
      catalog
        .execute({ ...event.call, byPerson: false })
        .then((receipt) => {
          if (receipt.status === "executed" && placeNow() !== previous) onMoved?.({ by: event.by ?? null, previous });
          return sendJson(CHAT_PATHS.catalogReceipts, "POST", { callId: event.callId, receipt });
        })
        .catch((error: unknown) => { reportError(error, `catalog:${event.call.key}`); });
    },
    [catalog, onMoved],
  );
  useAppEvents(onEvent);
  return null;
};
