import type { SettingsResponse } from "@contracts/settings";
import { ActionCatalog } from "@shared/catalog/catalog";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../test/render";
import { FocusModeProvider } from "./frame/focus-mode";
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
    <FocusModeProvider>
      <RouterProvider router={router} />
    </FocusModeProvider>,
    { catalog },
  );
  return { catalog, router };
};

describe("the frame's actions", () => {
  beforeEach(() => {
    current = { settings: { theme: "light", language: null, dock: { side: "bottom", visibility: "shown" }, background: "shipped" }, hasOwnBackground: false };
    saved = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        if (String(input).includes("/api/settings") && init?.method === "PUT") {
          const patch = JSON.parse(String(init.body)) as { dock?: object; theme?: "dark" };
          saved.push(patch);
          current = { ...current, settings: { ...current.settings, ...patch, dock: { ...current.settings.dock, ...patch.dock } } };
          return json(current);
        }
        if (String(input).includes("/api/settings")) return json(current);
        return new Response(null, { status: 204 });
      }),
    );
  });

  afterEach(() => vi.unstubAllGlobals());

  it("does from a recorded script of calls exactly what the clicks do", async () => {
    const clicked = start();
    await screen.findByText("Projects page");
    await userEvent.click(screen.getByRole("link", { name: "Settings" }));
    await screen.findByText("Settings page");
    await userEvent.click(screen.getByRole("button", { name: "Dock options" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Left" }));
    await waitFor(() => expect(saved).toHaveLength(1));
    await userEvent.click(screen.getByRole("button", { name: "Dock options" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Focus mode" }));
    await screen.findByRole("button", { name: "Leave focus mode" });
    const byClicks = { path: clicked.router.state.location.pathname, saved: [...saved], state: clicked.catalog.state() };
    document.body.innerHTML = "";

    current = { settings: { theme: "light", language: null, dock: { side: "bottom", visibility: "shown" }, background: "shipped" }, hasOwnBackground: false };
    saved = [];
    const scripted = start();
    await screen.findByText("Projects page");
    const script = [
      { key: "app.go", args: { page: "settings" } },
      { key: "dock.move", args: { side: "left" } },
      { key: "focus.enter", args: {} },
    ];
    for (const [index, call] of script.entries()) {
      const receipt = await scripted.catalog.execute({ ...call, idempotencyKey: `script-${index}` });
      expect(receipt.status).toBe("executed");
    }
    await screen.findByRole("button", { name: "Leave focus mode" });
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
