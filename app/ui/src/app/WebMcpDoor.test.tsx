import { ALERT_PATHS } from "@contracts/alerts";
import type { SettingsResponse } from "@contracts/settings";
import { DEFAULT_ATTACHMENTS, DEFAULT_CHARACTERS, DEFAULT_CHAT, DEFAULT_VOICE } from "@contracts/settings";
import { ACTION_KINDS, NO_ARGUMENTS, toolNameOf } from "@contracts/catalog";
import { useAction } from "@shared/catalog/context";
import { ActionCatalog } from "@shared/catalog/catalog";
import type { WebMcpTool } from "@shared/catalog/webmcp";
import { screen } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { UP_TO_DATE } from "../../test/updates";
import { renderWithProviders } from "../../test/render";
import { stubFetch } from "../../test/fetch-stub";
import { Frame } from "./frame/Frame";
import { abortReason } from "../../test/abort";

const settings = (): SettingsResponse => ({
  settings: { theme: "light", language: null, dock: { side: "bottom", visibility: "shown" }, background: "shipped", chatPanels: {}, showToolCalls: true, commentKind: "note", tourSeen: true, updateChecks: true, askBefore: "writes", contextThresholds: { amber: 60, red: 80 }, models: { connections: {}, roles: {}, projects: {} }, assistantPlace: { inline: "end", inlineOffset: 20, block: "bottom", blockOffset: 20 }, colors: { primary: "indigo", secondary: "violet" }, textScale: 100, corners: "standard", density: "comfortable", contrast: "standard", motion: "system", voice: DEFAULT_VOICE, attachments: DEFAULT_ATTACHMENTS, characters: DEFAULT_CHARACTERS, chat: DEFAULT_CHAT },
  hasOwnBackground: false,
});

class StandIn {
  readonly tools = new Map<string, WebMcpTool>();

  readonly registerTool = (tool: WebMcpTool, options?: { signal?: AbortSignal }): Promise<void> => {
    if (options?.signal?.aborted) return Promise.reject(abortReason(options.signal));
    if (this.tools.has(tool.name)) return Promise.reject(new Error(`duplicate ${tool.name}`));
    const remove = (): void => {
      if (this.tools.get(tool.name) === tool) this.tools.delete(tool.name);
    };
    options?.signal?.addEventListener("abort", remove);
    this.tools.set(tool.name, tool);
    return Promise.resolve();
  };

  names(): string[] {
    return [...this.tools.keys()].sort();
  }

  execute(name: string, input: Record<string, unknown>): Promise<unknown> {
    const tool = this.tools.get(name);
    if (tool === undefined) throw new Error(`no tool ${name}`);
    return tool.execute(input, { signal: new AbortController().signal });
  }
}

/** A stand-in Settings page with one action of its own, so the tools change with the screen. */
const SettingsPage = () => {
  useAction(
    () => ({
      descriptor: { key: "settings.reset", kind: ACTION_KINDS.write, description: "Reset the settings.", arguments: NO_ARGUMENTS },
      run: () => Promise.resolve(),
    }),
    [],
  );
  return <p>Settings page</p>;
};

const namesOf = (catalog: ActionCatalog): string[] => catalog.list().map((entry) => toolNameOf(entry.key)).sort();

const renderPage = (catalog: ActionCatalog) => {
  const router = createMemoryRouter([{ element: <Frame />, children: [{ path: "/", element: <p>Projects page</p> }, { path: "/settings", element: <SettingsPage /> }] }], {
    initialEntries: ["/"],
  });
  renderWithProviders(
    <RouterProvider router={router} />,
    { catalog },
  );
};

describe("the WebMCP door on the page", () => {
  beforeEach(() => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200, headers: { "content-type": "application/json" } });
    stubFetch(({ url }) => {
      if (url.includes("/api/settings")) return json(settings());
      if (url.endsWith("/api/projects")) return json({ listPath: "/list", projects: [] });
      if (url === "/api/updates") return json(UP_TO_DATE);
      if (url === ALERT_PATHS.now) return json({ alerts: [], aside: 0, at: 0 });
      return json({});
    });
  });

  afterEach(() => {
    Reflect.deleteProperty(document, "modelContext");
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("loads the page and registers nothing when the browser has no WebMCP", async () => {
    expect(Reflect.get(document, "modelContext")).toBeUndefined();
    renderPage(new ActionCatalog());
    expect(await screen.findByText("Projects page")).toBeInTheDocument();
    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(screen.getByText("Projects page")).toBeInTheDocument();
  });

  it("registers the current screen's actions, follows them when the screen changes, and returns the catalog's receipt", async () => {
    const standin = new StandIn();
    Object.defineProperty(document, "modelContext", { configurable: true, value: standin });
    const catalog = new ActionCatalog();
    const execute = vi.spyOn(catalog, "execute");
    renderPage(catalog);
    expect(await screen.findByText("Projects page")).toBeInTheDocument();
    await expect.poll(() => standin.names(), { timeout: 3000 }).toEqual(namesOf(catalog));
    expect(standin.names()).toContain("app_go");
    expect(standin.names()).not.toContain("settings_reset");

    const revision = catalog.state().revision;
    const receipt = await standin.execute("app_go", { page: "settings", expectedRevision: revision });
    expect(execute).toHaveBeenCalledWith(expect.objectContaining({ key: "app.go", args: { page: "settings" }, expectedRevision: revision }));
    expect(receipt).toBe(await execute.mock.results[0]?.value);
    expect(receipt).toMatchObject({ status: "executed", key: "app.go", state: { path: "/settings" } });
    expect(await screen.findByText("Settings page")).toBeInTheDocument();

    await expect.poll(() => standin.names(), { timeout: 3000 }).toEqual(namesOf(catalog));
    expect(standin.names()).toContain("settings_reset");
  });
});
