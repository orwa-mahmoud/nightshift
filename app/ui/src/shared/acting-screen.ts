/** One id per open screen, so the server can send an agent's call to exactly one of them. */
export const SCREEN_ID = crypto.randomUUID();

/** Where the tabs of this browser keep which of them the agents act in: the one the person was in last. */
const KEPT = "nightshift:acting-screen";

const take = (): void => { localStorage.setItem(KEPT, SCREEN_ID); };

/** Whether this is the tab the person was in last, or no other tab says so: agents act in it, and answers are read aloud in it. */
export const agentsActHere = (): boolean => {
  const kept = localStorage.getItem(KEPT);
  return kept === null || kept === SCREEN_ID;
};

/** Keeps the agents in the tab the person was in last, and calls `onTaken` each time that becomes this one. Answers how to stop. */
export const followPerson = (onTaken: () => void): (() => void) => {
  const taken = (): void => {
    take();
    onTaken();
  };
  const leave = (): void => { if (localStorage.getItem(KEPT) === SCREEN_ID) localStorage.removeItem(KEPT); };
  // The tab the agents acted in was closed, so one that is still open takes its place.
  const onStorage = (event: StorageEvent): void => { if (event.key === KEPT && event.newValue === null) taken(); };
  if (document.hasFocus() || agentsActHere()) taken();
  window.addEventListener("focus", taken);
  window.addEventListener("pagehide", leave);
  window.addEventListener("storage", onStorage);
  return () => {
    window.removeEventListener("focus", taken);
    window.removeEventListener("pagehide", leave);
    window.removeEventListener("storage", onStorage);
    leave();
  };
};
