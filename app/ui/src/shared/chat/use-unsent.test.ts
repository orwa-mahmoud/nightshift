import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { useUnsent } from "./use-unsent";

/** More characters than a browser keeps for one site. */
const TOO_LONG = "x".repeat(6_000_000);

describe("a message not sent yet", () => {
  beforeEach(() => {
    vi.spyOn(console, "error").mockReturnValue(undefined);
    stubFetch(() => new Response(null, { status: 204 }));
  });
  afterEach(() => {
    sessionStorage.clear();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("stays in its box when it is too long for the browser to keep, and is kept again once it is shorter", () => {
    const { result } = renderHook(() => useUnsent("s1"));
    act(() => { result.current[1]("Read this log."); });
    act(() => { result.current[1](TOO_LONG); });
    expect(result.current[0]).toHaveLength(TOO_LONG.length);
    expect(renderHook(() => useUnsent("s1")).result.current[0]).toBe("");
    act(() => { result.current[1]("Read the end of this log."); });
    expect(renderHook(() => useUnsent("s1")).result.current[0]).toBe("Read the end of this log.");
  });
});
