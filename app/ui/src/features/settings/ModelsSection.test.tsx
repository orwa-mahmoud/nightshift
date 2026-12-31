import type { ModelPreferences } from "@contracts/settings";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { agentOf, connectionOf, modelOf, overviewOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ModelsSection } from "./ModelsSection";

/** Enough models for a connection's list to have a search. */
const FAST = Array.from({ length: 10 }, (_, at) => `fast-${String(at)}`);
const SLOW = Array.from({ length: 10 }, (_, at) => `slow-${String(at)}`);

const CLAUDE = agentOf("claude", [], {
  title: "Claude Code",
  listsModels: true,
  connections: [
    connectionOf("sign-in", { label: "Subscription", models: [modelOf("opus"), modelOf("sonnet", { alias: "Everyday" }), modelOf("haiku"), modelOf("retired", { origin: "configured" })] }),
    connectionOf("work", { label: "Work", models: [modelOf("opus")] }),
    connectionOf("many", { label: "Many", models: [...FAST, ...SLOW].map((id) => modelOf(id)) }),
  ],
});

/** Answers the page's reads from `kept`, applies each change the page sends the way the server does, and records it. */
const serve = (start: ModelPreferences) => {
  let kept = start;
  const sent: unknown[] = [];
  stubFetch(({ url, method, body }) => {
    if (url === "/api/settings" && method === "PUT") {
      sent.push(body);
      const patch = (body as { models: { connections?: Record<string, Partial<ModelPreferences["connections"][string]>>; roles?: ModelPreferences["roles"] } }).models;
      const connections = { ...kept.connections };
      for (const [key, change] of Object.entries(patch.connections ?? {})) connections[key] = { order: [], hidden: [], disabled: [], ...connections[key], ...change };
      kept = { ...kept, connections, roles: { ...kept.roles, ...patch.roles } };
      return Response.json({ settings: { models: kept }, hasOwnBackground: false });
    }
    if (url === "/api/settings") return Response.json({ settings: { models: kept }, hasOwnBackground: false });
    if (url === "/api/agents") return Response.json(overviewOf(["claude"], { titles: { claude: "Claude Code" } }));
    if (url === "/api/agents/claude") return Response.json(CLAUDE);
    if (url === "/api/projects") return Response.json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
    return new Response(null, { status: 404 });
  });
  return sent;
};

const NONE: ModelPreferences = { connections: {}, roles: {}, projects: {} };

const connection = async (key: string) => {
  const found = (await screen.findAllByTestId("model-connection")).find((block) => block.getAttribute("data-connection") === key);
  if (found === undefined) throw new Error(`no connection ${key} on the page`);
  // A connection's models stay folded under one line until they are asked for.
  const line = within(found).queryByRole("button", { expanded: false });
  if (line !== null) fireEvent.click(line);
  return found;
};
const rows = (block: HTMLElement) => within(block).getAllByTestId("model-row").map((row) => row.getAttribute("data-model"));

describe("the models in Settings", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("lists every model under its agent and connection, and marks one the agent no longer lists", async () => {
    serve(NONE);
    renderWithProviders(<ModelsSection />);
    const signIn = await connection("claude/sign-in");
    expect(within(signIn).getByText("Claude Code · Subscription")).toBeInTheDocument();
    expect(rows(signIn)).toEqual(["opus", "sonnet", "haiku", "retired"]);
    expect(within(signIn).getByText("Everyday")).toBeInTheDocument();
    // The model only the person wrote down stays listed, and says so.
    expect(within(signIn).getAllByTestId("model-unreported")).toHaveLength(1);
    expect(within(signIn).getByTestId("model-unreported")).toHaveTextContent("No longer listed by Claude Code");
    // The same model on another connection is listed on its own.
    expect(rows(await connection("claude/work"))).toEqual(["opus"]);
  });

  it("moves a model by dragging it or by stepping it, and saves the order for that connection only", async () => {
    const sent = serve(NONE);
    renderWithProviders(<ModelsSection />);
    const signIn = await connection("claude/sign-in");
    const row = (model: string) => within(signIn).getAllByTestId("model-row").find((candidate) => candidate.getAttribute("data-model") === model) ?? signIn;
    const data = { effectAllowed: "", setData: vi.fn() };
    fireEvent.dragStart(row("haiku"), { dataTransfer: data });
    fireEvent.dragOver(row("opus"), { dataTransfer: data });
    fireEvent.drop(row("opus"), { dataTransfer: data });
    await waitFor(() => { expect(sent).toEqual([{ models: { connections: { "claude/sign-in": { order: ["haiku", "opus", "sonnet", "retired"] } } } }]); });
    await waitFor(() => { expect(rows(signIn)).toEqual(["haiku", "opus", "sonnet", "retired"]); });
    fireEvent.click(within(signIn).getByRole("button", { name: "Move Everyday down" }));
    await waitFor(() => { expect(sent[1]).toEqual({ models: { connections: { "claude/sign-in": { order: ["haiku", "opus", "retired", "sonnet"] } } } }); });
    // The other connection's order was never touched.
    expect(rows(await connection("claude/work"))).toEqual(["opus"]);
  });

  it("hides a model and turns one off as two separate switches, and both stay listed to turn back on", async () => {
    const sent = serve(NONE);
    renderWithProviders(<ModelsSection />);
    const signIn = await connection("claude/sign-in");
    fireEvent.click(within(signIn).getByRole("switch", { name: "Show haiku in lists" }));
    await waitFor(() => { expect(sent[0]).toEqual({ models: { connections: { "claude/sign-in": { hidden: ["haiku"] } } } }); });
    fireEvent.click(within(signIn).getByRole("switch", { name: "Make opus available for new choices" }));
    await waitFor(() => { expect(sent[1]).toEqual({ models: { connections: { "claude/sign-in": { disabled: ["opus"] } } } }); });
    await waitFor(() => { expect(within(signIn).getAllByTestId("model-row").map((row) => row.getAttribute("data-standing"))).toEqual(["shown", "shown", "disabled", "hidden"]); });
    // What the pickers list comes first, each part in the person's order.
    expect(rows(signIn)).toEqual(["sonnet", "retired", "opus", "haiku"]);
    // Turning it back on puts it back, in its place.
    fireEvent.click(within(signIn).getByRole("switch", { name: "Show haiku in lists" }));
    await waitFor(() => { expect(sent[2]).toEqual({ models: { connections: { "claude/sign-in": { hidden: [] } } } }); });
  });

  it("hides both of two models switched off one right after the other", async () => {
    const sent = serve(NONE);
    renderWithProviders(<ModelsSection />);
    const signIn = await connection("claude/sign-in");
    fireEvent.click(within(signIn).getByRole("switch", { name: "Show haiku in lists" }));
    fireEvent.click(within(signIn).getByRole("switch", { name: "Show opus in lists" }));
    await waitFor(() => { expect(sent).toHaveLength(2); });
    expect(sent[1]).toEqual({ models: { connections: { "claude/sign-in": { hidden: ["haiku", "opus"] } } } });
  });

  it("turns every model off at once, then lists the one turned back on first", async () => {
    const sent = serve(NONE);
    renderWithProviders(<ModelsSection />);
    const signIn = await connection("claude/sign-in");
    fireEvent.click(within(signIn).getByRole("switch", { name: "Show all of these in lists" }));
    await waitFor(() => { expect(sent[0]).toEqual({ models: { connections: { "claude/sign-in": { hidden: ["opus", "sonnet", "haiku", "retired"] } } } }); });
    fireEvent.click(await within(signIn).findByRole("switch", { name: "Show haiku in lists", checked: false }));
    await waitFor(() => { expect(sent[1]).toEqual({ models: { connections: { "claude/sign-in": { hidden: ["opus", "sonnet", "retired"] } } } }); });
    await waitFor(() => { expect(rows(signIn)).toEqual(["haiku", "opus", "sonnet", "retired"]); });
    // On again for all of them, from a part of them.
    fireEvent.click(within(signIn).getByRole("switch", { name: "Show all of these in lists" }));
    await waitFor(() => { expect(sent[2]).toEqual({ models: { connections: { "claude/sign-in": { hidden: [] } } } }); });
  });

  it("switches only the models a search found, and leaves the others as they are", async () => {
    const sent = serve({ ...NONE, connections: { "claude/many": { order: [], hidden: [], disabled: ["fast-1"] } } });
    renderWithProviders(<ModelsSection />);
    const many = await connection("claude/many");
    fireEvent.change(within(many).getByRole("searchbox"), { target: { value: "slow" } });
    expect(rows(many)).toEqual(SLOW);
    fireEvent.click(within(many).getByRole("switch", { name: "Make all of these available for new choices" }));
    await waitFor(() => { expect(sent[0]).toEqual({ models: { connections: { "claude/many": { disabled: ["fast-1", ...SLOW] } } } }); });
  });

  it("keeps a model hidden in another tab when this one hides the next", async () => {
    const sent = serve(NONE);
    renderWithProviders(<ModelsSection />);
    const signIn = await connection("claude/sign-in");
    await fetch("/api/settings", { method: "PUT", body: JSON.stringify({ models: { connections: { "claude/sign-in": { hidden: ["haiku"] } } } }) });
    fireEvent.click(within(signIn).getByRole("switch", { name: "Show opus in lists" }));
    await waitFor(() => { expect(sent).toHaveLength(2); });
    expect(sent[1]).toEqual({ models: { connections: { "claude/sign-in": { hidden: ["haiku", "opus"] } } } });
  });

  it("keeps a different order for one role, apart from the order of every picker", async () => {
    const sent = serve({ ...NONE, connections: { "claude/sign-in": { order: ["sonnet"], hidden: [], disabled: [] } } });
    renderWithProviders(<ModelsSection />);
    const signIn = await connection("claude/sign-in");
    expect(rows(signIn)).toEqual(["sonnet", "opus", "haiku", "retired"]);
    fireEvent.click(screen.getByRole("combobox", { name: "Set the order for" }));
    fireEvent.click(await screen.findByRole("option", { name: "Reviewers" }));
    expect(await within(signIn).findByText("Uses the same order as all model lists.")).toBeInTheDocument();
    fireEvent.click(within(signIn).getByRole("button", { name: "Move haiku up" }));
    await waitFor(() => { expect(sent).toEqual([{ models: { roles: { reviewer: { "claude/sign-in": ["sonnet", "haiku", "opus", "retired"] } } } }]); });
    expect(await within(signIn).findByText("Has its own order.")).toBeInTheDocument();
    expect(rows(signIn)).toEqual(["sonnet", "haiku", "opus", "retired"]);
    // Back to every picker: the general order is as it was.
    fireEvent.click(screen.getByRole("combobox", { name: "Set the order for" }));
    fireEvent.click(await screen.findByRole("option", { name: "All model lists" }));
    await waitFor(() => { expect(rows(signIn)).toEqual(["sonnet", "opus", "haiku", "retired"]); });
  });
});
