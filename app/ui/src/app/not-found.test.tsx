import type { SettingsResponse } from "@contracts/settings";
import { DEFAULT_ATTACHMENTS, DEFAULT_CHARACTERS, DEFAULT_CHAT, DEFAULT_VOICE } from "@contracts/settings";
import { screen, waitFor } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../test/render";
import { stubFetch } from "../../test/fetch-stub";
import { isAppPage, router } from "./router";

const SETTINGS: SettingsResponse = { settings: { theme: "light", language: null, dock: { side: "bottom", visibility: "shown" }, background: "shipped", chatPanels: {}, showToolCalls: true, commentKind: "note", tourSeen: true, updateChecks: true, askBefore: "writes", contextThresholds: { amber: 60, red: 80 }, models: { connections: {}, roles: {}, projects: {} }, assistantPlace: { inline: "end", inlineOffset: 20, block: "bottom", blockOffset: 20 }, colors: { primary: "indigo", secondary: "violet" }, textScale: 100, corners: "standard", density: "comfortable", contrast: "standard", motion: "system", voice: DEFAULT_VOICE, attachments: DEFAULT_ATTACHMENTS, characters: DEFAULT_CHARACTERS, chat: DEFAULT_CHAT }, hasOwnBackground: false };

describe("an address no page answers", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("says the page does not exist, inside the app, and logs no failure", async () => {
    const reported: string[] = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST" && url.includes("client-errors")) reported.push((body as { message: string }).message);
      if (url === "/api/settings") return Response.json(SETTINGS);
      return new Response(null, { status: 404 });
    });
    renderWithProviders(<RouterProvider router={createMemoryRouter(router.routes, { initialEntries: ["/signatures"] })} />);
    expect(await screen.findByText("That page does not exist.")).toBeInTheDocument();
    expect(screen.queryByText(/This page failed to show/)).toBeNull();
    // The frame's own reads fail in this bare server, and say so; the address itself is no failure.
    expect(reported.filter((message) => !message.includes("failed with 404"))).toEqual([]);
  });

  it("tells the app's own pages from a file on the computer, which starts at the root too", () => {
    expect(["/", "/projects/p1/shifts/word-tools?section=items", "/sessions/s1"].map(isAppPage)).toEqual([true, true, true]);
    expect(["/work/tidepool/index.md", "//elsewhere.example/projects/p1", "https://elsewhere.example/"].map(isAppPage)).toEqual([false, false, false]);
  });

  it("opens a saved link to a shift's earlier address at its page, with the section it names", async () => {
    stubFetch(({ url }) => (url === "/api/settings" ? Response.json(SETTINGS) : new Response(null, { status: 404 })));
    const memory = createMemoryRouter(router.routes, { initialEntries: ["/projects/p1/runs/2026-11-18~export-notes/floor?at=3#now"] });
    renderWithProviders(<RouterProvider router={memory} />);
    await waitFor(() => { expect(memory.state.location).toMatchObject({ pathname: "/projects/p1/shifts/2026-11-18~export-notes/floor", search: "?at=3", hash: "#now" }); });
  });

  it("leads the folder every project sits under to the project list", async () => {
    stubFetch(({ url }) => (url === "/api/settings" ? Response.json(SETTINGS) : new Response(null, { status: 404 })));
    const memory = createMemoryRouter(router.routes, { initialEntries: ["/projects"] });
    renderWithProviders(<RouterProvider router={memory} />);
    await waitFor(() => { expect(memory.state.location.pathname).toBe("/"); });
    expect(screen.queryByText("That page does not exist.")).toBeNull();
  });
});
