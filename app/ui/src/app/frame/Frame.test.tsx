import type { SettingsResponse } from "@contracts/settings";
import { DEFAULT_ATTACHMENTS, DEFAULT_CHARACTERS, DEFAULT_CHAT, DEFAULT_VOICE } from "@contracts/settings";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { stubFetch } from "../../../test/fetch-stub";
import { Frame } from "./Frame";

const settings = (theme: "light" | "dark"): SettingsResponse => ({
  settings: { theme, language: null, dock: { side: "bottom", visibility: "shown" }, background: "shipped", chatPanels: {}, showToolCalls: true, commentKind: "note", tourSeen: true, updateChecks: true, askBefore: "writes", contextThresholds: { amber: 60, red: 80 }, models: { connections: {}, roles: {}, projects: {} }, assistantPlace: { inline: "end", inlineOffset: 20, block: "bottom", blockOffset: 20 }, colors: { primary: "indigo", secondary: "violet" }, textScale: 100, corners: "standard", density: "comfortable", contrast: "standard", motion: "system", voice: DEFAULT_VOICE, attachments: DEFAULT_ATTACHMENTS, characters: DEFAULT_CHARACTERS, chat: DEFAULT_CHAT },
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
    <RouterProvider router={router} />,
  );
  return router;
};

describe("the frame", () => {
  beforeEach(() => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    stubFetch(({ url }) =>
      url.includes("/api/settings")
        ? new Response(JSON.stringify(settings("light")), { status: 200, headers: { "content-type": "application/json" } })
        : new Response(null, { status: 204 }),
    );
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("shows a broken page's failure in place and keeps the dock working", async () => {
    const router = renderFrame("/broken");
    expect(await screen.findByText("This page failed to show. The rest of the app still works.")).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("link", { name: "Settings" }));
    expect(await screen.findByText("Settings page")).toBeInTheDocument();
    expect(router.state.location.pathname).toBe("/settings");
  });

  it("takes Tab from the assistant's button into its panel, and gives the focus back to the button on Escape", async () => {
    renderFrame("/");
    const launcher = await screen.findByRole("button", { name: "Open the assistant" });
    launcher.focus();
    await userEvent.keyboard("{Enter}");
    const panel = await screen.findByTestId("chat-panel");
    await userEvent.tab();
    expect(panel).toContainElement(document.activeElement as HTMLElement);

    await userEvent.keyboard("{Escape}");
    expect(screen.queryByTestId("chat-panel")).toBeNull();
    await waitFor(() => { expect(screen.getByRole("button", { name: "Open the assistant" })).toHaveFocus(); });
  });

  it("keeps the focus inside the panel while it fills the window", async () => {
    renderFrame("/");
    await userEvent.click(await screen.findByRole("button", { name: "Open the assistant" }));
    const panel = await screen.findByTestId("chat-panel");
    screen.getByRole("button", { name: "Full screen" }).focus();
    await userEvent.keyboard("{Enter}");
    expect(screen.getByRole("button", { name: "Exit full screen" })).toHaveFocus();
    for (let step = 0; step < 30; step += 1) {
      await userEvent.tab();
      expect(panel).toContainElement(document.activeElement as HTMLElement);
    }
  });
});
