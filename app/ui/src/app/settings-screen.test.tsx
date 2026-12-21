import type { SettingsResponse } from "@contracts/settings";
import { DEFAULT_ATTACHMENTS, DEFAULT_CHARACTERS, DEFAULT_CHAT, DEFAULT_VOICE } from "@contracts/settings";
import { ActionCatalog } from "@shared/catalog/catalog";
import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Frame } from "./frame/Frame";
import { stubFetch } from "../../test/fetch-stub";
import { renderWithProviders } from "../../test/render";
import { SettingsPage } from "@features/settings/SettingsPage";

let current: SettingsResponse;
let saved: unknown[];
let refuse: boolean;

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

const start = () => {
  const router = createMemoryRouter([{ element: <Frame />, children: [{ path: "/settings", element: <SettingsPage /> }] }], { initialEntries: ["/settings"] });
  renderWithProviders(
    <RouterProvider router={router} />,
    { catalog: new ActionCatalog() },
  );
};

describe("the settings screen", () => {
  beforeEach(() => {
    current = { settings: { theme: "light", language: null, dock: { side: "bottom", visibility: "shown" }, background: "shipped", showToolCalls: true, commentKind: "note", tourSeen: true, updateChecks: true, askBefore: "writes", contextThresholds: { amber: 60, red: 80 }, models: { connections: {}, roles: {}, projects: {} }, assistantPlace: { inline: "end", inlineOffset: 20, block: "bottom", blockOffset: 20 }, colors: { primary: "indigo", secondary: "violet" }, textScale: 100, corners: "standard", density: "comfortable", contrast: "standard", motion: "system", voice: DEFAULT_VOICE, attachments: DEFAULT_ATTACHMENTS, characters: DEFAULT_CHARACTERS, chat: DEFAULT_CHAT }, hasOwnBackground: true };
    saved = [];
    refuse = false;
    stubFetch(({ url, method, body }) => {
      if (url.includes("/api/settings") && method === "PUT") {
        if (refuse) return json({ error: "invalid-settings" }, 400);
        saved.push(body);
        const patch = body as { dock?: object };
        current = { ...current, settings: { ...current.settings, ...patch, dock: { ...current.settings.dock, ...patch.dock } } };
        return json(current);
      }
      if (url.includes("/api/settings")) return json(current);
      return new Response(null, { status: 204 });
    });
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("saves each change the moment it is made", async () => {
    start();
    await userEvent.click(await screen.findByRole("radio", { name: "Dark" }));
    await waitFor(() => { expect(saved).toEqual([{ theme: "dark" }]); });
    await userEvent.click(screen.getByRole("radio", { name: "None" }));
    await waitFor(() => { expect(saved).toContainEqual({ background: "none" }); });
    await userEvent.click(screen.getByRole("radio", { name: "Collapsed to one button" }));
    await waitFor(() => { expect(saved).toContainEqual({ dock: { visibility: "collapsed" } }); });
    expect(screen.getByRole("button", { name: "Remove my image" })).toBeInTheDocument();
  });

  it("shows the size its text is drawn at, and follows it as the size changes", async () => {
    let drawn = 16;
    let resized: () => void = () => undefined;
    vi.stubGlobal("ResizeObserver", class {
      constructor(callback: () => void) { this.callback = callback; }
      private readonly callback: () => void;
      readonly observe = (element: Element): void => { if (element.textContent === "Text size") resized = this.callback; };
      readonly unobserve = (): void => undefined;
      readonly disconnect = (): void => undefined;
    });
    const styleOf = window.getComputedStyle.bind(window);
    vi.spyOn(window, "getComputedStyle").mockImplementation((element, pseudo) => {
      const style = styleOf(element, pseudo);
      if (element.textContent === "Text size") Object.defineProperty(style, "fontSize", { value: `${String(drawn)}px` });
      return style;
    });
    start();
    expect(await screen.findByText("16 px · 100%")).toBeInTheDocument();
    drawn = 20;
    act(() => { resized(); });
    expect(await screen.findByText("20 px · 100%")).toBeInTheDocument();
  });

  it("puts the look back as the app came, and then has nothing left to restore", async () => {
    current = { ...current, settings: { ...current.settings, textScale: 125, corners: "round" } };
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Restore" }));
    await waitFor(() => { expect(saved).toEqual([expect.objectContaining({ textScale: 100, corners: "standard" })]); });
    await waitFor(() => { expect(screen.queryByRole("button", { name: "Restore" })).toBeNull(); });
  });

  it("says in plain words when a change is refused", async () => {
    refuse = true;
    start();
    await userEvent.click(await screen.findByRole("radio", { name: "Dark" }));
    expect(await screen.findByText(/does not accept the value/)).toBeInTheDocument();
    expect(saved).toEqual([]);
  });

  it("says why a comment kind could not be saved, beside it", async () => {
    refuse = true;
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Shifts" }));
    await userEvent.click(await screen.findByRole("combobox", { name: "New comments on a receipt start as" }));
    await userEvent.click(await screen.findByRole("option", { name: /^A question/ }));
    expect(await screen.findByText(/does not accept the value/)).toBeInTheDocument();
    expect(saved).toEqual([]);
  });
});
