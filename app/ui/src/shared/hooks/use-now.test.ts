import { MINUTE_MS } from "@core/time";
import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useNow } from "./use-now";

beforeEach(() => { vi.useFakeTimers({ now: 0 }); });
afterEach(() => { vi.useRealTimers(); });

it("counts from the present when it starts again after a pause", () => {
  const { result, rerender } = renderHook(({ ticking }) => useNow(ticking, MINUTE_MS), { initialProps: { ticking: false } });
  act(() => { vi.advanceTimersByTime(60 * MINUTE_MS); });
  rerender({ ticking: true });
  expect(result.current).toBe(60 * MINUTE_MS);
});
