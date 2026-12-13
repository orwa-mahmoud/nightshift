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

/** Registers an action while the component that owns it is on screen. */
export const useAction = (definition: () => ActionDefinition, deps: DependencyList): void => {
  const catalog = useCatalog();
  useEffect(() => catalog.register(definition()), [catalog, ...deps]);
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

/** The app's state revision now, kept current: it moves whenever the screen does. */
export const useRevision = (): number => {
  const catalog = useCatalog();
  return useSyncExternalStore((listener) => catalog.subscribe(listener), () => catalog.state().revision);
};

let counter = 0;
/** A replay id for a call a person's click makes. */
export const clickCallId = (key: string): string => {
  counter += 1;
  return `click-${key}-${String(Date.now())}-${String(counter)}`;
};

/** A call made by the person's own click: its own replay id, and no approval asked of them. */
export const clickCall = (key: string, args: Readonly<Record<string, unknown>> = {}) => ({ key, args, idempotencyKey: clickCallId(key), byPerson: true });
