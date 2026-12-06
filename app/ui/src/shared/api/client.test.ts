import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiError, sendJson } from "./client";

const answer = (status: number, body?: unknown) => vi.fn(() => Promise.resolve(new Response(body === undefined ? null : JSON.stringify(body), { status })));

describe("the API client", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("takes an empty answer as done", async () => {
    vi.stubGlobal("fetch", answer(HTTP_STATUS.noContent));
    await expect(sendJson("/api/catalog/receipts", "POST", { callId: "c" })).resolves.toBeUndefined();
  });

  it("carries the server's error code", async () => {
    vi.stubGlobal("fetch", answer(HTTP_STATUS.badRequest, { error: ERROR_CODES.invalidRequest }));
    await expect(sendJson("/api/x", "POST", {})).rejects.toEqual(expect.objectContaining({ code: ERROR_CODES.invalidRequest, status: HTTP_STATUS.badRequest }));
    await expect(sendJson("/api/x", "POST", {})).rejects.toBeInstanceOf(ApiError);
  });
});
