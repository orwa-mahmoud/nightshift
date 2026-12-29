import { Listeners } from "@core/listeners";
import { useSyncExternalStore } from "react";

/** Why the person's last act was saved without their signature; null once they read it. */
let reason: string | null = null;
const listeners = new Listeners();

const become = (next: string | null): void => {
  if (reason === next) return;
  reason = next;
  listeners.tell();
};

/** Reads an answer's `warning`: what an act that still stands says when it could not be signed. */
export const noteUnsigned = (answer: unknown): void => {
  if (typeof answer === "object" && answer !== null && "warning" in answer && typeof answer.warning === "string") become(answer.warning);
};

export const forgetUnsigned = (): void => { become(null); };

export const useUnsigned = (): string | null => useSyncExternalStore(listeners.subscribe, () => reason);
