import type { Character, CharacterChoice, CharactersResponse, CharacterWork } from "@contracts/characters";
import { CHARACTER_PATHS } from "@contracts/characters";
import type { FolderListing } from "@contracts/projects";
import { PROJECT_PATHS } from "@contracts/projects";
import type { SkillsResponse, SkillSummary } from "@contracts/skills";
import { SKILL_PATHS } from "@contracts/skills";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { characterOf, charactersOf } from "../../../test/characters";
import { holdRequests, type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { CharactersPage } from "./CharactersPage";

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

const ANA = characterOf("ana", "Ana", { instructions: "Reads closely.\n\nStyle: Plain.", avatar: "A", skills: [{ source: "lib1", key: "pdf", enabled: true }] });
const BO = characterOf("bo", "Bo");
const WORK: CharacterWork[] = [{ kind: "session", id: "s1", council: null, title: "Fix the export", host: "claude", model: "opus", nameThen: "Annie", at: "2026-12-12T10:00:00Z" }];

let state: CharactersResponse;

const LIB_PDF: SkillSummary = { source: "lib1", key: "pdf", description: "Fill PDF forms.", folder: "/libs/team/pdf", origin: null };
const OTHER_PDF: SkillSummary = { source: "lib2", key: "pdf", description: "Read PDFs aloud.", folder: "/libs/other/pdf", origin: null };
const SKILLS: SkillsResponse = {
  sources: [
    { id: "personal", name: "", kind: "personal", path: "/app/skills", state: "ready", problem: null },
    { id: "lib1", name: "Team", kind: "library", path: "/libs/team", state: "ready", problem: null },
    { id: "lib2", name: "Other", kind: "library", path: "/libs/other", state: "ready", problem: null },
    { id: "lib3", name: "Gone", kind: "library", path: "/libs/gone", state: "missing", problem: "/libs/gone is not there" },
  ],
  skills: [LIB_PDF, OTHER_PDF],
  problems: [],
};
let skills: SkillsResponse;
/** What a copy waits for before it is made. */
let copying: Promise<void>;
const HOME: FolderListing = { path: "/home/me", parent: "/home", home: "/home/me", entries: [{ name: "skills", path: "/home/me/skills", hasNightshift: false }] };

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
    skills = SKILLS;
    copying = Promise.resolve();
    sent = [];
    stubFetch((request) => {
      const { url, method, body } = request;
      if (url.startsWith("/api/skill")) {
        if (method !== "GET") sent.push(request);
        if (url === SKILL_PATHS.customize) {
          const made: SkillSummary = { source: "personal", key: (body as { as: string }).as, description: LIB_PDF.description, folder: "/app/skills/my-pdf", origin: { source: "lib1", sourceName: "Team", key: "pdf" } };
          skills = { ...skills, skills: [...skills.skills, made] };
          return copying.then(() => json({ skill: { ...made, instructions: "Use forms.md." } }, 201));
        }
        if (url === SKILL_PATHS.skills && method === "POST") {
          if ((body as { key: string }).key === "pdf-taken") return json({ error: "invalid-request", detail: "you already have a skill called pdf-taken: choose another key" }, 400);
          return json({ skill: { ...(body as object), source: "personal", folder: "/app/skills/x", origin: null } }, 201);
        }
        const own = skills.skills.find((skill) => skill.source === "personal" && url === SKILL_PATHS.skill("personal", skill.key));
        if (own !== undefined) return json({ skill: { ...own, instructions: `How to ${own.key}.`, ...(body as object | undefined) } });
        if (url === SKILL_PATHS.skill("lib1", "pdf")) return json({ skill: { ...LIB_PDF, instructions: "Use forms.md." } });
        return json(skills);
      }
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
      if (url.startsWith(PROJECT_PATHS.folders)) return json(HOME);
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
    await userEvent.click(await screen.findByRole("button", { name: "Architect" }));
    const form = await screen.findByTestId("character-form");
    expect(within(form).getByRole("textbox", { name: /Name/ })).toHaveValue("Architect");
    await userEvent.click(within(form).getByRole("button", { name: "Make character" }));
    await waitFor(() => {
      expect(lastSent()).toMatchObject({
        url: CHARACTER_PATHS.characters,
        method: "POST",
        body: { name: "Architect", instructions: "Thinks about structure first: boundaries, data flow and the trade-offs of each design.", example: "architect" },
      });
    });
  });

  it("opens a character with all it is told in one text, and sends exactly the fields a change touched", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Change Ana" }));
    const form = await screen.findByTestId("character-form");
    const instructions = within(form).getByRole("textbox", { name: /How it thinks and works/ });
    expect(instructions).toHaveValue("Reads closely.\n\nStyle: Plain.");
    expect(within(form).queryByRole("textbox", { name: "Style" })).toBeNull();
    await userEvent.type(instructions, " Be brief.");
    await userEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(lastSent()).toMatchObject({ url: CHARACTER_PATHS.character("ana"), method: "PATCH", body: { instructions: "Reads closely.\n\nStyle: Plain. Be brief." } }); });
    expect(Object.keys(lastSent()?.body as object)).toEqual(["instructions"]);
  });

  it("adds a library's skill by its source, switches one off and removes one", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Change Ana" }));
    const form = await screen.findByTestId("character-form");
    const row = await within(form).findByTestId("character-skill");
    expect(row).toHaveTextContent("Fill PDF forms.");
    expect(row).toHaveTextContent("Team");
    // The other library's skill of the same name is offered on its own.
    await userEvent.type(within(form).getByRole("combobox", { name: "Add a skill" }), "aloud");
    await userEvent.click(await screen.findByRole("option", { name: "pdf — Read PDFs aloud." }));
    expect(within(form).queryByRole("combobox", { name: "Add a skill" })).toBeNull();
    expect(within(form).getByText("Every skill is already added")).toBeInTheDocument();
    await userEvent.click(within(form).getByRole("switch", { name: "Use pdf (Team)" }));
    await userEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => {
      expect(lastSent()).toMatchObject({ method: "PATCH", body: { skills: [{ source: "lib1", key: "pdf", enabled: false }, { source: "lib2", key: "pdf", enabled: true }] } });
    });
  });

  it("swaps a library's skill for the person's own copy, leaving the library's untouched", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Change Ana" }));
    const form = await screen.findByTestId("character-form");
    await userEvent.click(await within(form).findByRole("button", { name: "Make my own copy of pdf" }));
    const key = within(form).getByRole("textbox", { name: /Short name of your copy/ });
    await userEvent.clear(key);
    await userEvent.type(key, "my-p");
    // Enter that confirms the letters of an input method makes no copy yet.
    fireEvent.keyDown(key, { key: "Enter", isComposing: true });
    await userEvent.type(key, "df");
    await userEvent.click(within(form).getByRole("button", { name: "Make my copy of pdf" }));
    await waitFor(() => { expect(sent.find((request) => request.url === SKILL_PATHS.customize)?.body).toEqual({ source: "lib1", key: "pdf", as: "my-pdf" }); });
    await waitFor(() => { expect(within(form).getByTestId("character-skill")).toHaveAttribute("data-source", "personal"); });
    await userEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(lastSent()).toMatchObject({ method: "PATCH", body: { skills: [{ source: "personal", key: "my-pdf", enabled: true }] } }); });
    expect(sent.some((request) => request.method === "PATCH" && request.url.startsWith("/api/skills/lib1"))).toBe(false);
  });

  it("keeps a skill added while a copy of another is being made", async () => {
    let finish = (): void => undefined;
    copying = new Promise((resolve) => { finish = resolve; });
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Change Ana" }));
    const form = await screen.findByTestId("character-form");
    await userEvent.click(await within(form).findByRole("button", { name: "Make my own copy of pdf" }));
    const key = within(form).getByRole("textbox", { name: /Short name of your copy/ });
    await userEvent.clear(key);
    await userEvent.type(key, "my-pdf");
    await userEvent.click(within(form).getByRole("button", { name: "Make my copy of pdf" }));
    await userEvent.click(within(form).getByRole("combobox", { name: "Add a skill" }));
    await userEvent.click(await screen.findByRole("option", { name: "pdf — Read PDFs aloud." }));
    finish();
    await waitFor(() => { expect(within(form).getAllByTestId("character-skill").map((row) => row.dataset.source)).toEqual(["personal", "lib2"]); });
  });

  it("shows a skill whose library is gone as missing, and keeps it until it is removed", async () => {
    state = charactersOf([characterOf("cy", "Cy", { skills: [{ source: "lib3", key: "lint", enabled: true }] })]);
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Change Cy" }));
    const form = await screen.findByTestId("character-form");
    expect(await within(form).findByTestId("character-skill-missing")).toHaveTextContent("Missing");
    expect(within(form).getByTestId("character-skill")).toHaveTextContent("Gone no longer offers it");
    await userEvent.click(within(form).getByRole("button", { name: "Remove the skill lint (Gone)" }));
    await userEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(lastSent()).toMatchObject({ method: "PATCH", body: { skills: [] } }); });
  });

  it("makes a skill of the person's own and says plainly when its short name is taken", async () => {
    open();
    const library = await screen.findByTestId("skill-library");
    expect(within(library).getAllByTestId("skill-source").find((row) => row.dataset.source === "lib3")).toHaveTextContent("Folder missing");
    await userEvent.click(within(library).getByRole("button", { name: "New skill" }));
    const form = await screen.findByTestId("skill-form");
    await userEvent.type(within(form).getByRole("textbox", { name: /^Short name/ }), "pdf-taken");
    await userEvent.type(within(form).getByRole("textbox", { name: /What it is for/ }), "Fill forms.");
    await userEvent.type(within(form).getByRole("textbox", { name: /Instructions/ }), "Use forms.md.");
    await userEvent.click(within(form).getByRole("button", { name: "Make skill" }));
    expect(await within(form).findByText(/you already have a skill called pdf-taken/)).toBeInTheDocument();
    expect(lastSent()).toMatchObject({ url: SKILL_PATHS.skills, method: "POST", body: { key: "pdf-taken", description: "Fill forms.", instructions: "Use forms.md." } });
  });

  it("reads a library's skill as it is there, with its instructions loaded on their own", async () => {
    open();
    const library = await screen.findByTestId("skill-library");
    const row = within(library).getAllByTestId("skill").find((candidate) => candidate.dataset.source === "lib1");
    if (row === undefined) throw new Error("the Team library's pdf is not listed");
    await userEvent.click(within(row).getByRole("button", { name: "Read the skill pdf" }));
    const read = await screen.findByTestId("library-skill");
    expect(within(read).getByRole("textbox", { name: /Instructions/ })).toHaveValue("Use forms.md.");
    expect(within(read).getByRole("textbox", { name: /Instructions/ })).toHaveAttribute("readonly");
  });

  it("adds a preferred seat by its agent and one of that agent's models, and none without an agent", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Change Bo" }));
    const form = await screen.findByTestId("character-form");
    await userEvent.click(within(form).getByRole("button", { name: "Add a seat" }));
    await userEvent.click(within(form).getByRole("button", { name: "Save" }));
    expect(await within(form).findByText("Pick an agent for this seat, or remove it.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.click(within(form).getByRole("combobox", { name: "Agent of preferred seat 1" }));
    await userEvent.click(await screen.findByRole("option", { name: "claude" }));
    await userEvent.click(within(form).getByRole("combobox", { name: "Model of preferred seat 1" }));
    await userEvent.click(await screen.findByRole("option", { name: "sonnet" }));
    await userEvent.click(within(form).getByRole("button", { name: "Save" }));
    await waitFor(() => {
      expect(lastSent()).toMatchObject({ method: "PATCH", body: { preferredSeats: [{ host: "claude", connection: null, model: "sonnet", effort: null }] } });
    });
  });

  it("asks before closing a form that holds typed text, and keeps it when the person stays", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Change Ana" }));
    const form = await screen.findByTestId("character-form");
    await userEvent.type(within(form).getByRole("textbox", { name: /How it thinks and works/ }), " Be brief.");
    await userEvent.click(within(form).getByRole("button", { name: "Cancel" }));
    const question = await screen.findByRole("dialog", { name: "Close without saving?" });
    await userEvent.click(within(question).getByRole("button", { name: "Cancel" }));
    expect(within(screen.getByTestId("character-form")).getByRole("textbox", { name: /How it thinks and works/ })).toHaveValue("Reads closely.\n\nStyle: Plain. Be brief.");
  });

  it("keeps the character being changed when the one closed before it is saved late", async () => {
    open();
    const answer = holdRequests("PATCH");
    const change = async (name: string) => {
      await userEvent.click(await screen.findByRole("button", { name: `Change ${name}` }));
      const form = within(await screen.findByTestId("character-form"));
      await userEvent.type(form.getByRole("textbox", { name: /How it thinks and works/ }), " Be brief.");
      return form;
    };
    await userEvent.click((await change("Ana")).getByRole("button", { name: "Save" }));
    await userEvent.keyboard("{Escape}");
    await userEvent.click(within(await screen.findByRole("dialog", { name: "Close without saving?" })).getByRole("button", { name: "Close without saving" }));
    await waitFor(() => { expect(screen.queryByTestId("character-form")).toBeNull(); });
    const form = await change("Bo");
    answer();
    await waitFor(() => { expect(form.getByRole("button", { name: "Save" })).not.toHaveAttribute("data-loading"); });
    expect(screen.getByTestId("character-form")).toBeInTheDocument();
  });

  it("keeps the skill being changed when the one closed before it is saved late, and sends only what was written", async () => {
    const ownSkill = (key: string): SkillSummary => ({ source: "personal", key, description: `To ${key}.`, folder: `/app/skills/${key}`, origin: null });
    skills = { ...SKILLS, skills: [...SKILLS.skills, ownSkill("lint"), ownSkill("sew")] };
    open();
    const answer = holdRequests("PATCH");
    const change = async (key: string) => {
      await userEvent.click(await screen.findByRole("button", { name: `Change the skill ${key}` }));
      const form = within(await screen.findByTestId("skill-form"));
      await userEvent.type(form.getByRole("textbox", { name: /Instructions/ }), " Be brief.");
      return form;
    };
    await userEvent.click((await change("lint")).getByRole("button", { name: "Save" }));
    await userEvent.keyboard("{Escape}");
    await userEvent.click(within(await screen.findByRole("dialog", { name: "Close without saving?" })).getByRole("button", { name: "Close without saving" }));
    await waitFor(() => { expect(screen.queryByTestId("skill-form")).toBeNull(); });
    const form = await change("sew");
    answer();
    await waitFor(() => { expect(lastSent()).toMatchObject({ url: SKILL_PATHS.skill("personal", "lint"), body: { instructions: "How to lint. Be brief." } }); });
    expect(lastSent()?.body).not.toHaveProperty("description");
    await new Promise((resolve) => { setTimeout(resolve, 50); });
    expect(form.getByRole("textbox", { name: /Instructions/ })).toHaveValue("How to sew. Be brief.");
    expect(screen.getByTestId("skill-form")).toBeInTheDocument();
  });

  it("adds the folder a person chose as a library", async () => {
    open();
    const form = await screen.findByTestId("add-skill-library");
    await userEvent.type(within(form).getByRole("textbox", { name: /^Library name/ }), "Shared");
    await userEvent.click(within(form).getByRole("button", { name: /^Choose it on the disk/ }));
    await userEvent.click(await screen.findByRole("button", { name: "Add skills" }));
    await userEvent.click(within(form).getByRole("button", { name: "Add library" }));
    await waitFor(() => { expect(lastSent()).toMatchObject({ url: SKILL_PATHS.libraries, method: "POST", body: { name: "Shared", path: "/home/me/skills" } }); });
  });

  it("forgets a library only once the person says so", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Forget the library Team" }));
    const question = await screen.findByRole("dialog");
    expect(sent).toEqual([]);
    await userEvent.click(within(question).getByRole("button", { name: "Forget" }));
    await waitFor(() => { expect(lastSent()).toMatchObject({ url: SKILL_PATHS.library("lib1"), method: "DELETE" }); });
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
