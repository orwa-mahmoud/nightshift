import type { SavedMemory, ToldFile } from "@contracts/told";
import { TOLD_PATHS } from "@contracts/told";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { beforeEach, describe, expect, it } from "vitest";
import { overviewOf } from "../../../test/agents";
import { type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { MemoriesPage } from "./MemoriesPage";

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
const memoryOf = (name: string, over: Partial<SavedMemory> = {}): SavedMemory => ({ host: "claude", path: `/m/${name}.md`, name, description: `About ${name}.`, project: "/work/lamp", tokens: 12, writtenAt: "2026-12-13T09:00:00Z", index: false, lock: null, ...over });

let memories: SavedMemory[];
let sent: StubRequest[];
/** Someone else wrote the file since it was opened. */
let isStale: boolean;

const open = () => renderWithProviders(<MemoryRouter><MemoriesPage /></MemoryRouter>);

describe("the page of saved memories", () => {
  beforeEach(() => {
    memories = [memoryOf("tea"), memoryOf("tests"), memoryOf("made", { host: "codex", project: null, lock: "agent" })];
    sent = [];
    isStale = false;
    let text = "Tea, never coffee.";
    stubFetch((request) => {
      const { url, method } = request;
      const path = new URL(url, "http://localhost").searchParams.get("path") ?? "";
      const file = (): ToldFile => ({ path, text, linkTo: null, removes: path, files: 1, index: "/m/MEMORY.md", lock: memories.find((one) => one.path === path)?.lock ?? null });
      if (method !== "GET") sent.push(request);
      if (method === "PUT") {
        if (isStale) return json({ error: "file-changed" }, 409);
        text = "Coffee.";
        return json(file());
      }
      if (method === "DELETE") {
        memories = memories.filter((one) => one.path !== path);
        return json({});
      }
      if (url === TOLD_PATHS.memories) return json({ memories, problems: [] });
      if (url.startsWith(TOLD_PATHS.file)) return json(file());
      if (url === "/api/agents") return json(overviewOf(["claude", "codex"], { titles: { claude: "Claude Code", codex: "Codex" } }));
      return json({}, 404);
    });
  });

  it("deletes a memory only after the person confirms, and shows the list without it", async () => {
    const user = userEvent.setup();
    open();
    await user.click(await screen.findByText("tea"));
    await user.click(await screen.findByRole("button", { name: "Delete" }));
    const question = await screen.findByRole("dialog", { name: "Delete tea?" });
    expect(question).toHaveTextContent("/m/tea.md");
    expect(sent).toEqual([]);
    await user.click(within(question).getByRole("button", { name: "Delete" }));
    await waitFor(() => { expect(screen.queryByText("tea")).not.toBeInTheDocument(); });
    expect(sent.map(({ method }) => method)).toEqual(["DELETE"]);
    expect(screen.getByText("tests")).toBeInTheDocument();
  });

  it("keeps what was typed when the file changed meanwhile", async () => {
    isStale = true;
    const user = userEvent.setup();
    open();
    await user.click(await screen.findByText("tea"));
    await user.click(await screen.findByRole("button", { name: "Edit" }));
    const field = await screen.findByRole("textbox", { name: "Text" });
    await user.clear(field);
    await user.type(field, "Coffee.");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    expect(field).toHaveValue("Coffee.");
    expect(sent.map(({ body }) => body)).toMatchObject([{ path: "/m/tea.md", text: "Coffee.", was: "Tea, never coffee." }]);
  });

  it("offers no change to a memory its agent's maker keeps to itself", async () => {
    const user = userEvent.setup();
    open();
    await user.click(await screen.findByText("made"));
    expect(await screen.findByTestId("told-lock")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Edit" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Delete" })).not.toBeInTheDocument();
  });
});
