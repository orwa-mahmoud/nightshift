import type { CharacterChoice } from "@contracts/characters";
import { CHARACTER_PATHS } from "@contracts/characters";
import type { CouncilDetail, CouncilParticipant } from "@contracts/council";
import type { Plan } from "@contracts/plans";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../../test/agents";
import { characterOf, charactersOf, NO_CHARACTER } from "../../../../test/characters";
import { type StubRequest, stubFetch } from "../../../../test/fetch-stub";
import { renderWithProviders } from "../../../../test/render";
import { CouncilPage } from "./CouncilPage";
import { NOTHING_LACKS, NO_ROLES } from "../../../../test/plans";

const PLAN: Plan = { key: "alpha", name: "Alpha", path: null, updated: null, contract: "# Alpha\n", gates: [], roles: NO_ROLES, items: [], record: null, ...NOTHING_LACKS };
const AT = "2026-12-12T10:00:00Z";
const participantOf = (id: string, label: string, character: CouncilParticipant["character"]): CouncilParticipant => ({
  id,
  label,
  seat: { host: "claude", connection: null, model: "opus", effort: null },
  sessionId: `s-${id}`,
  groups: [],
  context: null,
  state: "idle",
  edits: false,
  usedTokens: null,
  character,
});
const detailOf = (participants: readonly CouncilParticipant[]): CouncilDetail => ({
  council: { id: "c1", projectId: "p1", planKey: "alpha", title: "Which store", createdAt: AT, busy: false },
  settings: {
    context: "changes",
    independentFirst: true,
    turns: [],
    pace: "together",
    autonomy: "collaborative",
    ownerDecides: [],
    editing: { mode: "one", editors: [] },
    verifying: { mode: "others", count: 1, verifiers: [] },
    warnAtTokens: null,
    budgetTokens: null,
  },
  participants: [...participants],
  entries: [],
  planRevision: null,
  capacity: { cpus: 8, running: {} },
});
const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
const CHARACTERS = charactersOf([characterOf("ana", "Ana"), characterOf("bo", "Bo"), characterOf("old", "Old", { retired: true })]);

let detail: CouncilDetail;
let plain: boolean;
let sent: StubRequest[];

const start = (options?: Parameters<typeof renderWithProviders>[1]) => {
  const router = createMemoryRouter([{ path: "/projects/:projectId/plans/:planKey/councils/:councilId", element: <CouncilPage /> }], { initialEntries: ["/projects/p1/plans/alpha/councils/c1"] });
  renderWithProviders(<RouterProvider router={router} />, options);
};

const pick = async (name: string, option: string) => {
  await userEvent.click(await screen.findByRole("combobox", { name }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
};

describe("characters in a planning council", () => {
  beforeEach(() => {
    detail = detailOf([participantOf("p1", "Ana's seat", { character: "ana", from: "participant" }), participantOf("p2", "Second", NO_CHARACTER)]);
    plain = false;
    sent = [];
    stubFetch((request) => {
      const { url, method } = request;
      if (method !== "GET") {
        sent.push(request);
        if (url === CHARACTER_PATHS.choices) {
          const choice = request.body as CharacterChoice;
          detail = { ...detail, participants: detail.participants.map((participant) => (participant.id === choice.target ? { ...participant, character: choice.character === null ? NO_CHARACTER : { character: choice.character, from: "participant" } } : participant)) };
          return json(CHARACTERS);
        }
        if (url.endsWith("/participants")) return json({ participant: "p3" }, 201);
        return new Response(null, { status: 204 });
      }
      if (url === "/api/councils/c1") return json(detail);
      if (url.startsWith("/api/councils")) return json({ councils: [detail.council] });
      if (url === CHARACTER_PATHS.characters) return json(CHARACTERS);
      if (url === "/api/projects") return json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url === "/api/agents") return json(overviewOf(["claude"]));
      if (url === "/api/agents/claude") return json(agentOf("claude", ["opus"]));
      if (url === "/api/settings") return json({ settings: { models: { connections: {}, roles: {}, projects: {} }, characters: { plain } }, hasOwnBackground: false });
      return json({ plan: PLAN });
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("shows each participant's character and where it comes from", async () => {
    start();
    const [first, second] = await screen.findAllByTestId("effective-character");
    await waitFor(() => { expect(first).toHaveTextContent("Ana"); });
    expect(first).toHaveTextContent("chosen for this participant");
    expect(second).toHaveTextContent("No character");
  });

  it("chooses a participant's character, and clears it again", async () => {
    start();
    await screen.findAllByTestId("effective-character");
    await userEvent.click(screen.getByRole("button", { name: "Change: Second" }));
    await pick("Character of Second", "Bo");
    await waitFor(() => { expect(sent.at(-1)).toMatchObject({ url: CHARACTER_PATHS.choices, method: "POST", body: { scope: "participant", target: "p2", council: "c1", character: "bo" } }); });

    await userEvent.click(screen.getByRole("button", { name: "Change: Ana's seat" }));
    await userEvent.click(screen.getByRole("button", { name: "Reset the character for Ana's seat" }));
    await waitFor(() => { expect(sent.at(-1)).toMatchObject({ url: CHARACTER_PATHS.choices, body: { scope: "participant", target: "p1", council: "c1", character: null } }); });
    // The seat stays as it was.
    expect(sent.some((request) => request.method === "PATCH")).toBe(false);
  });

  it("opens a participant's list of characters over the cards, where the next one cannot cover it", async () => {
    start({ asInBrowser: true });
    const [card] = await screen.findAllByTestId("council-participant");
    await userEvent.click(screen.getByRole("button", { name: "Change: Ana's seat" }));
    const field = await screen.findByRole("combobox", { name: "Character of Ana's seat" });
    await userEvent.click(field);
    await waitFor(() => { expect(field).toHaveAttribute("aria-expanded", "true"); });
    const list = document.querySelector<HTMLElement>(`[id="${field.getAttribute("aria-controls") ?? ""}"]`);
    expect(list).toBeInTheDocument();
    expect(card).not.toContainElement(list);
  });

  it("seats a new participant as a character", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Add a participant" }));
    const join = await screen.findByTestId("council-join");
    await waitFor(async () => { await pick("Agent and model of the new participant", "claude · opus"); });
    await userEvent.click(within(join).getByRole("button", { name: "Change: more options of the new participant" }));
    await pick("Character of the new participant", "Ana");
    await userEvent.click(within(join).getByRole("button", { name: "Add to the council" }));
    await waitFor(() => { expect(sent.at(-1)).toMatchObject({ url: "/api/councils/c1/participants", method: "POST", body: { host: "claude", model: "opus", character: "ana" }, contentType: "application/json" }); });
  });

  it("in plain view shows each participant by agent and model alone", async () => {
    plain = true;
    start();
    const rows = await screen.findAllByTestId("council-participant");
    await waitFor(() => { expect(screen.queryByTestId("effective-character")).toBeNull(); });
    expect(rows[0]).toHaveTextContent("claude · opus");
    expect(screen.queryByTestId("character-avatar")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Add a participant" }));
    expect(screen.getByRole("combobox", { name: "Agent and model of the new participant" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Change: more options of the new participant" }));
    expect(await screen.findByRole("combobox", { name: "Groups of the new participant" })).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Character of the new participant" })).toBeNull();
  });
});
