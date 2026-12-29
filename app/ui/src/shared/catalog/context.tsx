import { createContext, type DependencyList, type ReactNode, useContext, useEffect, useMemo, useSyncExternalStore } from "react";
import type { ActionCatalog, ActionDefinition, CallRecord, PendingApproval } from "./catalog";

const CatalogContext = createContext<ActionCatalog | undefined>(undefined);

export const CatalogProvider = ({ catalog, children }: Readonly<{ catalog: ActionCatalog; children: ReactNode }>) => (
  <CatalogContext.Provider value={catalog}>{children}</CatalogContext.Provider>
);

export const useCatalog = (): ActionCatalog => {
  const catalog = useContext(CatalogContext);
  if (catalog === undefined) throw new Error("useCatalog is used outside CatalogProvider");
  return catalog;
};

/** Whether what is under it offers its actions. Of several alike on screen at once, such as chats, one does. */
const OffersContext = createContext(true);
export const OffersActions = OffersContext.Provider;

/** Registers an action while the component that owns it is on screen, and is the one of its kind that offers it. */
export const useAction = (definition: () => ActionDefinition, deps: DependencyList): void => {
  const catalog = useCatalog();
  const isOffered = useContext(OffersContext);
  useEffect(() => (isOffered ? catalog.register(definition()) : undefined), [catalog, isOffered, ...deps]);
};

/** The calls waiting for the person's answer, kept current. */
export const usePendingApprovals = (): readonly PendingApproval[] => {
  const catalog = useCatalog();
  const snapshot = useMemo(() => {
    let cached: PendingApproval[] = [];
    let key = "";
    return () => {
      const next = catalog.pending();
      const nextKey = next.map((entry) => entry.call.idempotencyKey).join("|");
      if (nextKey !== key) {
        key = nextKey;
        cached = next;
      }
      return cached;
    };
  }, [catalog]);
  return useSyncExternalStore((listener) => catalog.subscribe(listener), snapshot);
};

/** The calls agents made and the person-only changes, newest first, kept current. */
export const useCallHistory = (): readonly CallRecord[] => {
  const catalog = useCatalog();
  return useSyncExternalStore((listener) => catalog.subscribe(listener), () => catalog.history());
};

let counter = 0;
/** A replay id for a call a person's click makes. */
const clickCallId = (key: string): string => {
  counter += 1;
  return `click-${key}-${String(Date.now())}-${String(counter)}`;
};

/** A call made by the person's own click: its own replay id, and no approval asked of them. */
export const clickCall = (key: string, args: Readonly<Record<string, unknown>> = {}) => ({ key, args, idempotencyKey: clickCallId(key), byPerson: true });
