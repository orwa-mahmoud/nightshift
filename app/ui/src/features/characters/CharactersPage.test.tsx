import type { Character, CharacterChoice, CharactersResponse, CharacterWork } from "@contracts/characters";
import { CHARACTER_PATHS } from "@contracts/characters";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { characterOf, charactersOf } from "../../../test/characters";
import { type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { CharactersPage } from "./CharactersPage";

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

const ANA = characterOf("ana", "Ana", { description: "Reads closely.", style: "Plain", specialties: ["tests"], avatar: "A" });
const BO = characterOf("bo", "Bo");
const WORK: CharacterWork[] = [{ kind: "session", id: "s1", council: null, title: "Fix the export", host: "claude", model: "opus", nameThen: "Annie", at: "2026-12-12T10:00:00Z" }];

let state: CharactersResponse;

/** The choices as the server keeps them after one more. */
const chosen = (current: CharactersResponse, choice: CharacterChoice): CharactersResponse => {
  if (choice.scope === "person") return { ...current, personDefault: choice.character };
  const others = Object.entries(current.projects).filter(([project]) => project !== choice.target);
  const own = choice.target === undefined || choice.character === null ? [] : [[choice.target, choice.character] as const];
  return { ...current, projects: Object.fromEntries([...others, ...own]) };
};
let sent: StubRequest[];

const open = () => {
  renderWithProviders(
    <MemoryRouter>
      <CharactersPage />
    </MemoryRouter>,
  );
};

const optionsOf = async (name: string): Promise<string[]> => {
  await userEvent.click(screen.getByRole("combobox", { name }));
  const listed = (await screen.findAllByRole("option")).map((option) => option.textContent);
  await userEvent.keyboard("{Escape}");
  return listed;
};

const lastSent = () => sent.at(-1);

describe("the characters page", () => {
  beforeEach(() => {
    state = charactersOf([ANA, BO]);
    sent = [];
    stubFetch((request) => {
      const { url, method, body } = request;
      if (method !== "GET") {
        sent.push(request);
        if (url === CHARACTER_PATHS.characters) return json({ character: characterOf("new", (body as Character).name) }, 201);
        if (url === CHARACTER_PATHS.choices) {
          state = chosen(state, body as CharacterChoice);
          return json(state);
        }
        const id = url.slice(url.lastIndexOf("/") + 1);
        const changed = { ...(state.characters.find((character) => character.id === id) ?? ANA), ...(body as Partial<Character>) };
        state = { ...state, characters: state.characters.map((character) => (character.id === id ? changed : character)) };
        return json({ character: changed });
      }
      if (url === CHARACTER_PATHS.characters) return json(state);
      if (url === CHARACTER_PATHS.work("ana")) return json({ work: WORK });
      if (url === "/api/projects") return json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url === "/api/agents") return json(overviewOf(["claude"]));
      if (url === "/api/agents/claude") return json(agentOf("claude", ["opus", "sonnet"]));
      return json({ settings: {}, hasOwnBackground: false });
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("offers no picker to choose from until there is a character, and says where one will apply", async () => {
    state = charactersOf([]);
    open();
    expect(await screen.findByTestId("character-choices-empty")).toHaveTextContent("Once you have a character, choose here where it applies");
    expect(screen.queryByTestId("character-choice")).toBeNull();
  });

  it("makes a character from an example with the example's name, starter description and example", async () => {
    open();
    await userEvent.click(within(await screen.findByTestId("character-examples")).getByRole("button", { name: "Architect" }));
    const form = await screen.findByTestId("character-form");
    expect(within(form).getByRole("textbox", { name: /Name/ })).toHaveValue("Architect");
    await userEvent.click(within(form).getByRole("button", { name: "Make character" }));
    await waitFor(() => {
      expect(lastSent()).toMatchObject({
        url: CHARACTER_PATHS.characters,
        method: "POST",
        body: { name: "Architect", description: "Thinks about structure first: boundaries, data flow and the trade-offs of each design.", example: "architect" },
      });
    });
  });

  it("sends exactly the fields a change touched", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Change Ana" }));
    const form = await screen.findByTestId("character-form");
    const style = within(form).getByRole("textbox", { name: "Style" });
    await userEvent.clear(style);
    await userEvent.type(style, "Brief");
    await userEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(lastSent()).toMatchObject({ url: CHARACTER_PATHS.character("ana"), method: "PATCH", body: { style: "Brief" } }); });
    expect(Object.keys(lastSent()?.body as object)).toEqual(["style"]);
  });

  it("adds a preferred seat picked from the agents' models", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Change Bo" }));
    const form = await screen.findByTestId("character-form");
    await userEvent.click(within(form).getByRole("button", { name: "Add a seat" }));
    await waitFor(async () => {
      await userEvent.click(within(form).getByRole("combobox", { name: "Preferred seat 1" }));
      await userEvent.click(await screen.findByRole("option", { name: "claude · sonnet" }));
    });
    await userEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => {
      expect(lastSent()).toMatchObject({ method: "PATCH", body: { preferredSeats: [{ host: "claude", connection: null, model: "sonnet", effort: null }] } });
    });
  });

  it("retires a character: it leaves the pickers and stays, with its history, under Retired", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Retire Ana" }));
    await waitFor(() => { expect(lastSent()).toMatchObject({ url: CHARACTER_PATHS.character("ana"), method: "PATCH", body: { retired: true } }); });
    expect(Object.keys(lastSent()?.body as object)).toEqual(["retired"]);
    await screen.findByRole("button", { name: "Bring back Ana" });
    expect(await optionsOf("Your default")).toEqual(["Bo"]);
    await userEvent.click(screen.getByRole("button", { name: "Work history of Ana" }));
    const row = await screen.findByTestId("character-work-row");
    // The name, agent and model as they were recorded then.
    expect(row).toHaveTextContent("Annie");
    expect(row).toHaveTextContent("claude · opus");
    expect(row).toHaveTextContent("Fix the export");
  });

  it("chooses the person's default and a project's character, and resets each", async () => {
    open();
    await screen.findByRole("combobox", { name: "Your default" });
    await userEvent.click(screen.getByRole("combobox", { name: "Your default" }));
    await userEvent.click(await screen.findByRole("option", { name: "Ana" }));
    await waitFor(() => { expect(lastSent()).toMatchObject({ url: CHARACTER_PATHS.choices, method: "POST", body: { scope: "person", character: "ana" } }); });

    await userEvent.click(await screen.findByRole("combobox", { name: "Character for harbor" }));
    await userEvent.click(await screen.findByRole("option", { name: "Bo" }));
    await waitFor(() => { expect(lastSent()).toMatchObject({ url: CHARACTER_PATHS.choices, body: { scope: "project", target: "p1", character: "bo" } }); });

    await userEvent.click(await screen.findByRole("button", { name: "Reset the character for harbor" }));
    await waitFor(() => { expect(lastSent()).toMatchObject({ body: { scope: "project", target: "p1", character: null } }); });
    await userEvent.click(screen.getByRole("button", { name: "Reset the character for your default" }));
    await waitFor(() => { expect(lastSent()).toMatchObject({ body: { scope: "person", character: null } }); });
  });
});
