/** What a stand-in for a browser API rejects with once its signal is aborted: the signal's reason, as the browser does. */
export const abortReason = (signal: AbortSignal): Error => {
  const reason: unknown = signal.reason;
  return reason instanceof Error ? reason : new DOMException("aborted", "AbortError");
};
