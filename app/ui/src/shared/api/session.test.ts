import { API_PATHS, AUTH, HTTP_STATUS } from "@contracts/api";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { getJson } from "./client";
import { signIn, withPass } from "./session";

describe("how this browser signs in", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    localStorage.clear();
    window.history.replaceState(null, "", "/");
  });

  it("trades the code of its link for a session, leaves no code in the address, and sends the session itself", async () => {
    const calls = stubFetch(({ url, body, headers }) => {
      if (url !== API_PATHS.signIn) return Response.json({ with: headers.get(AUTH.sessionHeader) });
      const { code } = body as { code: string };
      return code === "c.1" ? Response.json({ session: "s1", pass: "p 1" }) : new Response(null, { status: HTTP_STATUS.unauthorized });
    });
    await signIn();
    expect(calls).not.toHaveBeenCalled();
    expect(withPass("/api/events")).toBe("/api/events");

    window.history.replaceState(null, "", `/projects/p1?${AUTH.codeParam}=c.1&tab=plans#top`);
    await signIn();
    expect(`${window.location.pathname}${window.location.search}${window.location.hash}`).toBe("/projects/p1?tab=plans#top");
    expect(document.cookie).toBe("");
    expect(await getJson(API_PATHS.projects)).toEqual({ with: "s1" });
    expect(withPass("/api/a?v=1")).toBe("/api/a?v=1&pass=p%201");

    // The same link again: its code is used, and the browser stays signed in.
    window.history.replaceState(null, "", `/?${AUTH.codeParam}=used`);
    await signIn();
    expect(window.location.search).toBe("");
    expect(await getJson(API_PATHS.projects)).toEqual({ with: "s1" });
  });
});
