import type { AppEvent } from "@contracts/events";
import { EVENT_TYPES } from "@contracts/events";
import type { ActionCall, HeldAs, HeldCall, Receipt } from "@contracts/catalog";
import { CHAT_PATHS } from "@contracts/chat";
import { getJson, sendJson } from "@shared/api/client";
import { reportError } from "@shared/api/report-error";
import { useAppEvents } from "@shared/api/use-app-events";
import { REQUESTER } from "@contracts/delegation";
import { aboutOf, projectOf } from "@shared/approval/about";
import type { ActionCatalog, CallOrigin } from "@shared/catalog/catalog";
import type { SessionsResponse } from "@shared/chat/api";
import { useCatalog } from "@shared/catalog/context";
import { type QueryClient, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useRef } from "react";
import { RECEIPT_STATUSES } from "@contracts/catalog";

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

/**
 * Who stands behind an agent's call: its session, read as it is now, so the character it acts as
 * when the call arrives is the representative the delegations are asked about.
 */
export const originOf = async (sessionId: string): Promise<CallOrigin> => {
  const { sessions } = await getJson<SessionsResponse>(CHAT_PATHS.sessions);
  const session = sessions.find((candidate) => candidate.id === sessionId);
  if (session === undefined) throw new Error(`the session ${sessionId} behind a catalog call is not in the session list`);
  return {
    onBehalf: { requester: REQUESTER, representative: session.character.character, delegation: null, agent: { sessionId: session.id, host: session.host, model: session.model } },
    projectId: session.projectId,
  };
};

/** Runs a forwarded call: a session's call with who stands behind it, an outside agent's as it is. */
const runForwarded = async (catalog: ActionCatalog, call: ActionCall, sessionId: string | undefined) => {
  if (sessionId === undefined) return catalog.execute(call, undefined, true);
  let origin: CallOrigin;
  try {
    origin = await originOf(sessionId);
  } catch (error) {
    return catalog.fail(call, error);
  }
  return catalog.execute(call, origin);
};

/** How the person is shown a call this page holds: its action, how it waits, and what it acts on by name. */
const heldAs = async (catalog: ActionCatalog, client: QueryClient, idempotencyKey: string): Promise<HeldAs | undefined> => {
  const waiting = catalog.pending().find((each) => each.call.idempotencyKey === idempotencyKey);
  if (waiting === undefined) return undefined;
  const { call, descriptor, mode, origin } = waiting;
  const projectId = origin?.projectId ?? null;
  try {
    return { descriptor, mode, about: await aboutOf(client, call, descriptor, projectId) };
  } catch (error) {
    // A record that cannot be read is still asked about, without its name.
    reportError(error, `approval:${call.key}`);
    return { descriptor, mode, about: { projectId: projectOf(call, descriptor, projectId), records: [], subject: null } };
  }
};

/** Tells the server how a forwarded call stands; one the person is asked about goes with how they are shown it. */
const post = (catalog: ActionCatalog, callId: string, receipt: Receipt, held?: HeldAs) =>
  sendJson(CHAT_PATHS.catalogReceipts, "POST", { callId, receipt: { ...receipt, onBehalf: catalog.behind(receipt.idempotencyKey) }, ...(held === undefined ? {} : { held }) });

/** Carries out the person's answer to a call: the one this page holds, or one it takes up from the server. */
const carryOut = async (catalog: ActionCatalog, held: HeldCall, approved: boolean): Promise<void> => {
  const { idempotencyKey } = held.call;
  if (catalog.pending().some((each) => each.call.idempotencyKey === idempotencyKey)) {
    // The call that is waiting on it posts the receipt.
    await catalog.decide(idempotencyKey, approved);
    return;
  }
  // One this page answered already is told again as it ended, never run twice.
  const answered = catalog.receipt(idempotencyKey);
  if (answered !== undefined && answered.status !== RECEIPT_STATUSES.awaitingApproval) {
    await post(catalog, held.callId, answered);
    return;
  }
  const origin = held.sessionId === null ? null : await originOf(held.sessionId);
  catalog.hold({ call: held.call, descriptor: held.descriptor, mode: held.mode, origin, forwarded: true });
  await post(catalog, held.callId, await catalog.decide(idempotencyKey, approved));
};

const placeNow = (): string => `${window.location.pathname}${window.location.search}`;

/**
 * Connects this screen's catalog to agents outside it: reports what it offers whenever that changes,
 * runs the calls the server forwards to it, posts each receipt back, and says when an agent's call
 * moved the screen.
 */
export const CatalogBridge = ({ onMoved }: Readonly<{ onMoved?: (move: AgentMove) => void }>) => {
  const catalog = useCatalog();
  const client = useQueryClient();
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
      if (event.type === EVENT_TYPES.catalogAnswer && event.screenId === SCREEN_ID) {
        carryOut(catalog, event.held, event.approved).catch((error: unknown) => { reportError(error, `catalog:${event.held.call.key}`); });
        return;
      }
      if (event.type !== EVENT_TYPES.catalogCall || event.screenId !== SCREEN_ID) return;
      // A forwarded call comes from an agent, so it always goes through approval.
      const previous = placeNow();
      runForwarded(catalog, { ...event.call, byPerson: false }, event.by?.sessionId)
        .then(async (receipt) => {
          if (receipt.status === RECEIPT_STATUSES.executed && placeNow() !== previous) onMoved?.({ by: event.by ?? null, previous });
          if (receipt.status !== RECEIPT_STATUSES.awaitingApproval) return post(catalog, event.callId, receipt);
          // The agent waits while the person is asked, and hears their answer.
          await post(catalog, event.callId, receipt, await heldAs(catalog, client, receipt.idempotencyKey));
          return post(catalog, event.callId, await catalog.settled(receipt.idempotencyKey));
        })
        .catch((error: unknown) => { reportError(error, `catalog:${event.call.key}`); });
    },
    [catalog, client, onMoved],
  );
  useAppEvents(onEvent);
  return null;
};
