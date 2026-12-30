import type { SettingsResponse } from "@contracts/settings";
import { DEFAULT_ATTACHMENTS, DEFAULT_CHARACTERS, DEFAULT_CHAT, DEFAULT_VOICE } from "@contracts/settings";
import { ActionCatalog } from "@shared/catalog/catalog";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../test/render";
import { stubFetch } from "../../test/fetch-stub";
import { Frame } from "./frame/Frame";

let current: SettingsResponse;
let saved: unknown[];

const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200, headers: { "content-type": "application/json" } });

const start = () => {
  const catalog = new ActionCatalog();
  const router = createMemoryRouter(
    [{ element: <Frame />, children: [{ path: "/", element: <p>Projects page</p> }, { path: "/settings", element: <p>Settings page</p> }] }],
    { initialEntries: ["/"] },
  );
  renderWithProviders(
    <RouterProvider router={router} />,
    { catalog },
  );
  return { catalog, router };
};

describe("the frame's actions", () => {
  beforeEach(() => {
    current = { settings: { theme: "light", language: null, dock: { side: "bottom", visibility: "shown" }, background: "shipped", chatPanels: {}, showToolCalls: true, commentKind: "note", tourSeen: true, updateChecks: true, askBefore: "writes", contextThresholds: { amber: 60, red: 80 }, models: { connections: {}, roles: {}, projects: {} }, assistantPlace: { inline: "end", inlineOffset: 20, block: "bottom", blockOffset: 20 }, colors: { primary: "indigo", secondary: "violet" }, textScale: 100, corners: "standard", density: "comfortable", contrast: "standard", motion: "system", voice: DEFAULT_VOICE, attachments: DEFAULT_ATTACHMENTS, characters: DEFAULT_CHARACTERS, chat: DEFAULT_CHAT }, hasOwnBackground: false };
    saved = [];
    stubFetch(({ url, method, body }) => {
      if (url.includes("/api/settings") && method === "PUT") {
        const patch = body as { dock?: object; theme?: "dark" };
        saved.push(patch);
        current = { ...current, settings: { ...current.settings, ...patch, dock: { ...current.settings.dock, ...patch.dock } } };
        return json(current);
      }
      if (url.includes("/api/settings")) return json(current);
      return new Response(null, { status: 204 });
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("does from a recorded script of calls exactly what the clicks do", async () => {
    const clicked = start();
    await screen.findByText("Projects page");
    await userEvent.click(await screen.findByRole("link", { name: "Settings" }));
    await screen.findByText("Settings page");
    await userEvent.click(screen.getByRole("button", { name: "Collapse" }));
    await waitFor(() => { expect(saved).toHaveLength(1); });
    const byClicks = { path: clicked.router.state.location.pathname, saved: [...saved], state: clicked.catalog.state() };
    document.body.innerHTML = "";

    current = { settings: { theme: "light", language: null, dock: { side: "bottom", visibility: "shown" }, background: "shipped", chatPanels: {}, showToolCalls: true, commentKind: "note", tourSeen: true, updateChecks: true, askBefore: "writes", contextThresholds: { amber: 60, red: 80 }, models: { connections: {}, roles: {}, projects: {} }, assistantPlace: { inline: "end", inlineOffset: 20, block: "bottom", blockOffset: 20 }, colors: { primary: "indigo", secondary: "violet" }, textScale: 100, corners: "standard", density: "comfortable", contrast: "standard", motion: "system", voice: DEFAULT_VOICE, attachments: DEFAULT_ATTACHMENTS, characters: DEFAULT_CHARACTERS, chat: DEFAULT_CHAT }, hasOwnBackground: false };
    saved = [];
    const scripted = start();
    await screen.findByText("Projects page");
    const script = [
      { key: "app.go", args: { page: "settings" } },
      { key: "dock.visibility", args: { visibility: "collapsed" } },
    ];
    for (const [index, call] of script.entries()) {
      const receipt = await scripted.catalog.execute({ ...call, idempotencyKey: `script-${String(index)}` });
      expect(receipt.status).toBe("executed");
    }
    await waitFor(() => { expect(saved).toHaveLength(1); });
    expect(scripted.router.state.location.pathname).toBe(byClicks.path);
    expect(saved).toEqual(byClicks.saved);
    expect({ ...scripted.catalog.state(), revision: 0 }).toEqual({ ...byClicks.state, revision: 0 });
  });

  it("lets a call planned on the last receipt's revision through, and refuses one planned before a click", async () => {
    const { catalog } = start();
    await screen.findByText("Projects page");
    const went = await catalog.execute({ key: "app.go", args: { page: "settings" }, idempotencyKey: "go" });
    expect(went.state.path).toBe("/settings");
    const moved = await catalog.execute({ key: "dock.move", args: { side: "right" }, expectedRevision: went.state.revision, idempotencyKey: "move" });
    expect(moved.status).toBe("executed");
    await userEvent.click(screen.getByRole("link", { name: "Projects" }));
    await screen.findByText("Projects page");
    const stale = await catalog.execute({ key: "theme.set", args: { theme: "dark" }, expectedRevision: moved.state.revision, idempotencyKey: "late" });
    expect(stale.status).toBe("stale");
    expect(stale.state.path).toBe("/");
  });
});
