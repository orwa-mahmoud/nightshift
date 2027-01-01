import { createContext, useContext, useEffect, useMemo } from "react";
import { useCrewAlert } from "./alert-link";
import { useAlerts } from "./api";

/** The processes the alert the address names is about, by their numbers. */
const AlertedContext = createContext<ReadonlySet<number>>(new Set());
export const AlertedProvider = AlertedContext.Provider;

/** Whether the alert the person came from is about the process `pid`. */
export const useIsAlerted = (): ((pid: number) => boolean) => {
  const pids = useContext(AlertedContext);
  return (pid) => pids.has(pid);
};

/** What the crew marks for the alert the address names, brought into view once it is there. */
export const useAlerted = () => {
  const { kind, clear } = useCrewAlert();
  const { data } = useAlerts();
  const pids = useMemo(() => new Set(data?.alerts.find((alert) => alert.kind === kind)?.processes.map(({ pid }) => pid)), [data, kind]);
  const isThere = kind !== null && pids.size > 0;
  useEffect(() => {
    if (isThere) document.querySelector("[data-alerted]")?.scrollIntoView({ block: "center" });
  }, [isThere, kind]);
  return { kind, clear, pids };
};
