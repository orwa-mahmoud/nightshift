import type { CharacterChoice, CharactersResponse } from "@contracts/characters";
import { CHARACTER_PATHS } from "@contracts/characters";
import type { ChatEvent, SessionDetail } from "@contracts/chat";
import { CHAT_PATHS } from "@contracts/chat";
import { DEFAULT_VOICE } from "@contracts/settings";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { characterOf, charactersOf } from "../../../test/characters";
import { type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ChatView } from "./ChatView";

const AT = "2026-12-13T10:00:00Z";
// Ana is called Anna now; what she did keeps the name she had then.
const ANNA = characterOf("ana", "Anna", { avatar: "A", preferredSeats: [{ host: "claude", connection: null, model: "sonnet", effort: null }] });
const BO = characterOf("bo", "Bo");
const OLD = characterOf("old", "Old", { retired: true });

const detailOf = (character: SessionDetail["session"]["character"], events: readonly ChatEvent[] = []): SessionDetail => ({
  session: { id: "s1", host: "claude", connection: null, model: "opus", effort: null, purpose: "assistant", projectId: null, shiftId: null, title: "A talk", state: "idle", askBefore: "writes", planMode: false, skills: [], createdAt: AT, character },
  entries: [],
  pending: [],
  events: [...events, { kind: "message", role: "assistant", text: "Ready." } as const].map((event, index) => ({ seq: index + 1, turn: 1, at: AT, event })),
  lastSeq: events.length + 1,
  turn: 1,
  partial: "",
  thinking: "",
  queue: { revision: 0, mode: "each", messages: [] },
});

let detail: SessionDetail;
let characters: CharactersResponse;
let plain: boolean;
let sent: StubRequest[];

const open = async (options?: Parameters<typeof renderWithProviders>[1]) => {
  renderWithProviders(
    <MemoryRouter>
      <ChatView sessionId="s1" place="page" />
    </MemoryRouter>,
    options,
  );
  await screen.findByText("Ready.");
};

const openOptions = async () => { await userEvent.click(await screen.findByRole("button", { name: "Conversation options" })); };

describe("a conversation's character", () => {
  beforeEach(() => {
    detail = detailOf({ character: "ana", from: "project" });
    characters = charactersOf([ANNA, BO, OLD]);
    plain = false;
    sent = [];
    stubFetch((request) => {
      const { url, method } = request;
      if (method !== "GET") {
        sent.push(request);
        if (method === "PATCH") return Response.json(detail.session);
        // The server keeps the choice: the conversation's character is now its own, or the project's again.
        const picked = (request.body as CharacterChoice).character;
        detail = detailOf(picked === null ? { character: "ana", from: "project" } : { character: picked, from: "session" });
        return Response.json(characters);
      }
      if (url === CHAT_PATHS.sessions) return Response.json({ hosts: ["claude"], sessions: [] });
      if (url === CHARACTER_PATHS.characters) return Response.json(characters);
      if (url === "/api/agents") return Response.json(overviewOf(["claude"]));
      if (url === "/api/agents/claude") return Response.json(agentOf("claude", ["opus", "sonnet"]));
      if (url === "/api/settings") return Response.json({ settings: { voice: DEFAULT_VOICE, characters: { plain } }, hasOwnBackground: false });
      return Response.json(detail);
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("shows the character that applies and where it comes from", async () => {
    await open();
    const shown = await screen.findByTestId("effective-character");
    await waitFor(() => { expect(shown).toHaveTextContent("Anna"); });
    expect(shown).toHaveTextContent("the project's choice");
    expect(within(shown).getByTestId("character-avatar")).toHaveTextContent("A");
  });

  it("chooses a character for this conversation alone without moving it, and resets the choice", async () => {
    await open();
    await openOptions();
    const picker = await screen.findByRole("combobox", { name: "Character for this conversation" });
    await userEvent.click(picker);
    const offered = (await screen.findAllByRole("option")).map((option) => option.textContent);
    // A retired character is no longer offered.
    expect(offered).toEqual(["Anna", "Bo"]);
    await userEvent.click(screen.getByRole("option", { name: "Bo" }));
    await waitFor(() => { expect(sent).toHaveLength(1); });
    expect(sent[0]).toMatchObject({ url: CHARACTER_PATHS.choices, method: "POST", body: { scope: "session", target: "s1", character: "bo" } });

    await userEvent.click(await screen.findByRole("button", { name: "Reset the character for this conversation" }));
    await waitFor(() => { expect(sent).toHaveLength(2); });
    expect(sent[1]).toMatchObject({ url: CHARACTER_PATHS.choices, body: { scope: "session", target: "s1", character: null } });
    // Choosing never changed the conversation's seat.
    expect(sent.some((request) => request.method === "PATCH")).toBe(false);
  });

  it("opens the list of characters inside the options, so choosing in it is not a press outside them", async () => {
    await open({ asInBrowser: true });
    await openOptions();
    await userEvent.click(await screen.findByRole("combobox", { name: "Character for this conversation", hidden: true }));
    expect(screen.getByTestId("chat-options")).toContainElement(await screen.findByRole("option", { name: "Bo", hidden: true }));
  });

  it("moves the conversation to the character's preferred seat only when asked", async () => {
    await open();
    await openOptions();
    await userEvent.click(await screen.findByRole("button", { name: "Use Anna's seat" }));
    await waitFor(() => { expect(sent).toHaveLength(1); });
    expect(sent[0]).toMatchObject({ url: CHAT_PATHS.session("s1"), method: "PATCH", body: { model: "sonnet" } });
  });

  it("notes when the agent began acting as a character, under the name it had then", async () => {
    detail = detailOf({ character: "ana", from: "session" }, [
      { kind: "character", character: "ana", name: "Ana", host: "claude", model: "opus" },
      { kind: "character", character: null, name: null, host: "claude", model: "opus" },
    ]);
    await open();
    const notes = (await screen.findAllByTestId("chat-note")).filter((note) => note.dataset.note === "character");
    expect(notes.map((note) => note.textContent)).toEqual(["Now acting as Ana", "No character"]);
  });

  it("in plain view shows the agent and model, and no character name or mark", async () => {
    plain = true;
    detail = detailOf({ character: "ana", from: "session" }, [{ kind: "character", character: "ana", name: "Ana", host: "claude", model: "opus" }]);
    await open();
    await waitFor(() => { expect(screen.getAllByTestId("chat-note").find((note) => note.dataset.note === "character")).toHaveTextContent("Now on claude · opus"); });
    expect(screen.queryByTestId("chat-character")).toBeNull();
    expect(screen.queryByTestId("character-avatar")).toBeNull();
    expect(screen.queryByText(/Ana/)).toBeNull();
  });
});
