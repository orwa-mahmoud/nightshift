import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiError, getJson, sendJson } from "./client";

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

  it("carries what the server says is there when a read names something else", async () => {
    const detail = "there is no waiting plan named nite; plans: night";
    vi.stubGlobal("fetch", answer(HTTP_STATUS.notFound, { error: ERROR_CODES.notFound, detail }));
    await expect(getJson("/api/x")).rejects.toEqual(expect.objectContaining({ code: ERROR_CODES.notFound, detail }));
  });
});
