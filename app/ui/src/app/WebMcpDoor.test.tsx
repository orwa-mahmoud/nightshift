import type { SettingsResponse } from "@contracts/settings";
import { toolNameOf } from "@contracts/catalog";
import { ActionCatalog } from "@shared/catalog/catalog";
import type { WebMcpTool } from "@shared/catalog/webmcp";
import { screen } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../test/render";
import { stubFetch } from "../../test/fetch-stub";
import { FocusModeProvider } from "./frame/focus-mode";
import { Frame } from "./frame/Frame";
import { abortReason } from "../../test/abort";

const settings = (): SettingsResponse => ({
  settings: { theme: "light", language: null, dock: { side: "bottom", visibility: "shown" }, background: "shipped" },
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

const namesOf = (catalog: ActionCatalog): string[] => catalog.list().map((entry) => toolNameOf(entry.key)).sort();

const renderPage = (catalog: ActionCatalog) => {
  const router = createMemoryRouter([{ element: <Frame />, children: [{ path: "/", element: <p>Projects page</p> }] }], {
    initialEntries: ["/"],
  });
  renderWithProviders(
    <FocusModeProvider>
      <RouterProvider router={router} />
    </FocusModeProvider>,
    { catalog },
  );
};

describe("the WebMCP door on the page", () => {
  beforeEach(() => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    stubFetch(({ url }) =>
      url.includes("/api/settings")
        ? new Response(JSON.stringify(settings()), { status: 200, headers: { "content-type": "application/json" } })
        : new Response("{}", { status: 200, headers: { "content-type": "application/json" } }),
    );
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
    expect(standin.names()).toContain("focus_enter");
    expect(standin.names()).not.toContain("focus_exit");

    const revision = catalog.state().revision;
    const receipt = await standin.execute("focus_enter", { expectedRevision: revision });
    expect(execute).toHaveBeenCalledWith(expect.objectContaining({ key: "focus.enter", args: {}, expectedRevision: revision }));
    expect(receipt).toBe(await execute.mock.results[0]?.value);
    expect(receipt).toMatchObject({ status: "executed", key: "focus.enter", state: { focusMode: true } });
    expect(await screen.findByRole("button", { name: "Leave focus mode" })).toBeInTheDocument();

    await expect.poll(() => standin.names(), { timeout: 3000 }).toEqual(namesOf(catalog));
    expect(standin.names()).toContain("focus_exit");
    expect(standin.names()).not.toContain("focus_enter");
  });
});
