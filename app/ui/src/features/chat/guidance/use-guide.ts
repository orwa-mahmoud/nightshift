import type { Destination } from "@contracts/delegation";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import { reportError } from "@shared/api/report-error";
import { clickCallId, useCatalog } from "@shared/catalog/context";
import { guideSteps, REPRESENTATIVE_KEYS } from "@shared/delegation/guidance";
import { useCallback, useEffect, useRef, useState } from "react";

/** How long each page of a guide stays before the next opens, so the person sees the way. */
export const GUIDE_STEP_MS = 400;

/** Why a guide ended before its destination: the person moved the window, or a step failed. */
export const GUIDE_ENDINGS = { movedOn: "movedOn", failed: "failed" } as const;
export type GuideEnding = (typeof GUIDE_ENDINGS)[keyof typeof GUIDE_ENDINGS];

export interface Guide {
  readonly destination: Destination;
  readonly steps: readonly string[];
  /** How many steps are open so far. */
  readonly done: number;
  readonly paused: boolean;
  /** The window's revision after the last step this guide made; a step against any other is refused. */
  readonly revision: number;
}

/**
 * Guided navigation in this window: each step goes through the catalog's own `assistant.go`, planned
 * against the revision the guide last left the window at, so a step after the person moved is
 * refused and the guide stops instead of pulling them back. Pause holds the next step; cancel ends it.
 */
export const useGuide = () => {
  const catalog = useCatalog();
  const [guide, setGuide] = useState<Guide | null>(null);
  const [ending, setEnding] = useState<GuideEnding | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const live = useRef<Guide | null>(null);
  const keep = useCallback((next: Guide | null) => {
    live.current = next;
    setGuide(next);
  }, []);

  const step = useCallback(async () => {
    const current = live.current;
    if (current === null || current.paused || current.done >= current.steps.length) return;
    const path = current.steps[current.done] ?? current.destination.path;
    const receipt = await catalog.execute({ key: REPRESENTATIVE_KEYS.go, args: { path }, idempotencyKey: clickCallId(REPRESENTATIVE_KEYS.go), byPerson: true, expectedRevision: current.revision });
    // Cancelled or replaced while the step ran.
    if (live.current !== current) return;
    if (receipt.status !== RECEIPT_STATUSES.executed) {
      keep(null);
      setEnding(receipt.status === RECEIPT_STATUSES.stale ? GUIDE_ENDINGS.movedOn : GUIDE_ENDINGS.failed);
      return;
    }
    const next = { ...current, done: current.done + 1, revision: receipt.state.revision };
    keep(next);
    if (next.done < next.steps.length) timer.current = setTimeout(() => { advance.current(); }, GUIDE_STEP_MS);
  }, [catalog, keep]);

  /** Takes the next step; a step that throws ends the guide and is reported. */
  const advance = useRef<() => void>(() => undefined);
  useEffect(() => {
    advance.current = () => {
      step().catch((error: unknown) => {
        reportError(error, REPRESENTATIVE_KEYS.go);
        keep(null);
        setEnding(GUIDE_ENDINGS.failed);
      });
    };
  }, [step, keep]);

  /** Guides to a destination from the window as it was at `revision`: the moment the person asked. */
  const start = useCallback(
    (destination: Destination, revision: number) => {
      clearTimeout(timer.current);
      setEnding(null);
      keep({ destination, steps: guideSteps(destination), done: 0, paused: false, revision });
      advance.current();
    },
    [keep],
  );

  const pause = useCallback(() => {
    clearTimeout(timer.current);
    if (live.current !== null) keep({ ...live.current, paused: true });
  }, [keep]);

  const resume = useCallback(() => {
    if (live.current === null) return;
    keep({ ...live.current, paused: false });
    advance.current();
  }, [keep]);

  const cancel = useCallback(() => {
    clearTimeout(timer.current);
    keep(null);
  }, [keep]);

  useEffect(() => () => { clearTimeout(timer.current); }, []);

  const arrived = guide !== null && guide.done >= guide.steps.length;
  return { guide, arrived, ending, start, pause, resume, cancel, clearEnding: () => { setEnding(null); } };
};
