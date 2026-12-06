import type { SettingsResponse } from "@contracts/settings";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { FocusModeProvider } from "./focus-mode";
import { Frame } from "./Frame";

const settings = (theme: "light" | "dark"): SettingsResponse => ({
  settings: { theme, language: null, dock: { side: "bottom", visibility: "shown" }, background: "shipped" },
  hasOwnBackground: false,
});

const Broken = (): never => {
  throw new Error("this page is broken on purpose");
};

const Notes = () => <textarea aria-label="Notes" />;

const renderFrame = (path: string) => {
  const router = createMemoryRouter(
    [{ element: <Frame />, children: [{ path: "/", element: <Notes /> }, { path: "/broken", element: <Broken /> }, { path: "/settings", element: <p>Settings page</p> }] }],
    { initialEntries: [path] },
  );
  renderWithProviders(
    <FocusModeProvider>
      <RouterProvider router={router} />
    </FocusModeProvider>,
  );
  return router;
};

describe("the frame", () => {
  beforeEach(() => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) =>
        String(input).includes("/api/settings")
          ? new Response(JSON.stringify(settings("light")), { status: 200, headers: { "content-type": "application/json" } })
          : new Response(null, { status: 204 }),
      ),
    );
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("shows a broken page's failure in place and keeps the dock working", async () => {
    const router = renderFrame("/broken");
    expect(await screen.findByText("This page failed to show. The rest of the app still works.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("link", { name: "Settings" }));
    expect(await screen.findByText("Settings page")).toBeInTheDocument();
    expect(router.state.location.pathname).toBe("/settings");
  });

  it("hides the dock in focus mode and returns with the unsaved text intact", async () => {
    renderFrame("/");
    const notes = await screen.findByRole("textbox", { name: "Notes" });
    await userEvent.type(notes, "draft not saved yet");
    await userEvent.click(screen.getByRole("button", { name: "Dock options" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Focus mode" }));
    expect(screen.queryByRole("navigation", { name: "Main" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Leave focus mode" }));
    expect(await screen.findByRole("navigation", { name: "Main" })).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Notes" })).toHaveValue("draft not saved yet");
  });
});
