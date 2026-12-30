import { type Receipt, RECEIPT_STATUSES } from "@contracts/catalog";
import { reportUnexplained, useFailureText } from "@shared/api/failure";
import { useMutation, useMutationState } from "@tanstack/react-query";
import { useCallback, useMemo } from "react";
import { clickCall, useCatalog } from "./context";
import { useReceiptProblem } from "./receipt-problem";

type Arguments = Readonly<Record<string, unknown>>;

/** One click: the thing it was made on, the action, and what runs it. */
interface Click {
  readonly id: string;
  readonly key: string;
  readonly run: () => Promise<Receipt>;
}

/** How the last click on one thing stands. */
export interface ClickState {
  /** The action on its way, one that waits its turn included; null when none is. */
  readonly busy: string | null;
  /** Whether that action waits for another to end first. */
  readonly waits: boolean;
  /** Why the last one did not go through, in the person's words; null when it did, or while one is on its way. */
  readonly error: string | null;
  /** The server's code for what went wrong, when it gave one. */
  readonly code: string | null;
  /** The action that went through last; null when the last one did not, or while one is on its way. */
  readonly done: string | null;
  /** What that action answered. */
  readonly result: unknown;
}

const QUIET: ClickState = { busy: null, waits: false, error: null, code: null, done: null, result: undefined };

/** What the mutation cache calls these clicks. */
const CLICKS = "clicks-on";

/**
 * Runs actions from the person's own clicks on one of several things a page shows, such as the cards of
 * a list, through the catalog an agent calls too. Each thing keeps its own progress, result and error by
 * its `id`, however many are clicked and whatever ends first, also while its card is out of sight. `place`
 * names the list. Clicks run side by side, or one after another when the actions of a `line` cannot run together.
 */
export const useClicksOn = (place: string, line?: string) => {
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const failure = useFailureText();
  const mutationKey = [CLICKS, place];
  const { mutateAsync } = useMutation({
    mutationKey,
    ...(line === undefined ? {} : { scope: { id: `${CLICKS}:${line}` } }),
    mutationFn: ({ run }: Click): Promise<Receipt> => run(),
    onError: (cause, { key }) => { reportUnexplained(cause, key); },
  });
  const clicks = useMutationState({
    filters: { mutationKey, exact: true },
    select: ({ state }) => ({ click: state.variables as Click, status: state.status, waits: state.isPaused, receipt: state.data as Receipt | undefined, cause: state.error }),
  });
  const states = useMemo(() => {
    const byId = new Map<string, ClickState>();
    // The last click on a thing says how it stands.
    for (const { click, status, waits, receipt, cause } of clicks) {
      if (status === "pending") byId.set(click.id, { ...QUIET, busy: click.key, waits });
      else if (status === "error") byId.set(click.id, { ...QUIET, error: failure(cause) });
      else if (receipt?.status === RECEIPT_STATUSES.executed) byId.set(click.id, { ...QUIET, done: click.key, result: receipt.result });
      else if (receipt !== undefined) byId.set(click.id, { ...QUIET, error: problemOf(receipt), code: receipt.code ?? null });
    }
    return byId;
  }, [clicks, failure, problemOf]);
  /** How the last click on the thing `id` stands. */
  const of = useCallback((id: string): ClickState => states.get(id) ?? QUIET, [states]);
  /** Runs `key` on the thing `id`, answering whether it ran. */
  const click = useCallback(
    (id: string, key: string, args: Arguments): Promise<boolean> => mutateAsync({ id, key, run: catalog.clicked(clickCall(key, args)) }).then((receipt) => receipt.status === RECEIPT_STATUSES.executed, () => false),
    [catalog, mutateAsync],
  );
  return { click, of, states };
};
