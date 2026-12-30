import type { AgentsOverview } from "@contracts/agents";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import type { ComputerFigures } from "@contracts/computer-use";
import type { ProjectStorage } from "@contracts/health";
import { type AddProjectRequest, type AddProjectResponse, type FolderListing, PROJECT_PATHS, type ProjectRecords, type ProjectsOverview, type ProjectsResponse, type ProjectState, type ProjectSummary, type RecordsResponse } from "@contracts/projects";
import { PERSON_CLICK_HEADER } from "@contracts/delegation";
import { type ProjectRemoval, REMOVAL_PATHS } from "@contracts/removal";
import { leftToRight } from "@core/direction";
import { ActionCatalog } from "@shared/catalog/catalog";
import { projectComputerPath } from "@shared/project-tabs";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, useLocation } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { stubFetch } from "../../../test/fetch-stub";
import { ProjectsPage } from "./ProjectsPage";
import { overviewOf } from "../../../test/agents";

const PROJECTS: ProjectsResponse = {
  listPath: "/home/ana/.config/nightshift/projects.md",
  projects: [
    { id: "p1", name: "harbor", path: "/work/harbor", records: ".nightshift", state: "ready" },
    { id: "p2", name: "fresh", path: "/work/fresh", records: ".nightshift", state: "not-set-up" },
    { id: "p3", name: "gone", path: "/work/gone", records: ".nightshift", state: "missing" },
  ],
};
const NOTHING_ON: ProjectsOverview = { projects: [], unreadable: [] };
const FOLDERS: FolderListing = {
  path: "/work",
  parent: "/",
  home: "/home/ana",
  entries: [
    { name: "harbor", path: "/work/harbor", hasNightshift: true, projectId: "p1" },
    { name: "third", path: "/work/third", hasNightshift: false },
  ],
};
const NO_PLUGIN: AgentsOverview = overviewOf([], { runtime: { state: "missing", source: null, root: null, version: null, detail: null } });
const FOUND = {
  projects: [
    { name: "harbor", path: "/work/harbor" },
    { name: "keel", path: "/work/keel" },
  ],
};

let posts: { url: string; body: unknown }[];
let listed: ProjectsResponse;
let foundAnswer: () => Response | Promise<Response>;
let setupAnswer: { done: boolean; said: string };
/** What deleting a project's Nightshift files would take, and what the core answers when it is asked to. */
let removalAnswer: ProjectRemoval;
let purgeAnswer: () => Response;
let addAnswer: (request: AddProjectRequest) => AddProjectResponse;
/** What the core answers to a change of a records folder. */
let recordsAnswer: Partial<RecordsResponse>;
/** The requests that carried the person's own click. */
let clicked: string[];

const KEPT: ProjectRecords = { folder: "/work/harbor/.nightshift", name: ".nightshift", chosenBy: "default", other: null, before: [], trouble: null };
const GONE: ProjectRecords = { folder: "/drive/harbor", name: "/drive/harbor", chosenBy: "list", other: null, before: [], trouble: { kind: "gone", said: "", command: "", left: null } };

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });

const REMOVAL: ProjectRemoval = {
  records: "/work/harbor/.nightshift",
  whyNot: null,
  usedBy: [],
  folders: [],
  shared: false,
  counts: { shifts: 12, archived: 5, plans: 2, drafts: null, decisions: 1, receipts: 40 },
  atWork: [],
  unsaved: [],
  kept: [],
};

/** Where the app is. */
const Address = () => <span data-testid="address">{useLocation().pathname}</span>;

const start = () => {
  const catalog = new ActionCatalog();
  renderWithProviders(
    <MemoryRouter>
      <ProjectsPage />
      <Address />
    </MemoryRouter>,
    { catalog },
  );
  return catalog;
};

describe("the projects screen", () => {
  beforeEach(() => {
    posts = [];
    listed = PROJECTS;
    foundAnswer = () => json(FOUND);
    setupAnswer = { done: true, said: "ok setup /work/fresh" };
    addAnswer = () => ({ project: { id: "p4", name: "third", path: "/work/third", state: "ready" } });
    recordsAnswer = {};
    removalAnswer = REMOVAL;
    purgeAnswer = () => json({ deleted: REMOVAL.records, kept: [], left: [] });
    clicked = [];
    stubFetch(({ url, method, body, headers }) => {
      if (method === "POST") {
        posts.push({ url, body });
        if (headers.get(PERSON_CLICK_HEADER) !== null) clicked.push(url);
        if (url === PROJECT_PATHS.records) return json({ done: false, able: true, atWork: [], from: "/work/harbor/.nightshift", to: "/work/harbor/night-notes", said: "move /work/harbor/.nightshift", project: listed.projects[0], ...recordsAnswer });
        if (url === PROJECT_PATHS.acceptLink) return json({ project: listed.projects[0] });
        if (url === REMOVAL_PATHS.purge) return purgeAnswer();
        if (url === PROJECT_PATHS.add) return json(addAnswer(body as AddProjectRequest));
        if (url === "/api/projects/setup") {
          const state = setupAnswer.done ? "ready" : "not-set-up";
          return json({ ...setupAnswer, project: { id: "p2", name: "fresh", path: "/work/fresh", state } });
        }
        return new Response(null, { status: 204 });
      }
      if (url.startsWith("/api/projects/folders")) return json(FOLDERS);
      if (url === "/api/projects/found") return foundAnswer();
      if (url.endsWith("/removal")) return json(removalAnswer);
      if (url === "/api/agents") return json(NO_PLUGIN);
      if (url === "/api/plugin") return json({ installed: true, root: "/p", version: "0.53.0" });
      if (url === PROJECT_PATHS.overview) return json(NOTHING_ON);
      return json(listed);
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("adds a folder picked from the server's listing", async () => {
    start();
    await userEvent.hover(await screen.findByRole("button", { name: "About this page" }));
    expect(await screen.findByText("Nightshift 0.53.0 found")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Add a project" }));
    const third = (await screen.findAllByTestId("folder-row")).find((row) => row.textContent.includes("third"));
    if (third === undefined) throw new Error("the third folder is not listed");
    await userEvent.click(third.querySelector("button:last-of-type") ?? third);
    await waitFor(() => { expect(posts).toContainEqual({ url: "/api/projects/add", body: { path: "/work/third" } }); });
    expect(await screen.findByText("third is on your list.")).toBeInTheDocument();
  });

  describe("when a project answers for the folder already", () => {
    /** Presses Add on the third folder, and answers the dialog. */
    const addThird = async () => {
      start();
      await userEvent.click(await screen.findByRole("button", { name: "Add a project" }));
      await userEvent.click(await screen.findByRole("button", { name: "Add third" }));
      return screen.findByTestId("folder-standing");
    };

    it("says that the folder is on the list, and opens that project", async () => {
      const [harbor] = PROJECTS.projects;
      if (harbor === undefined) throw new Error("the list holds no project");
      addAnswer = () => ({ project: harbor, outcome: "already" });
      const standing = await addThird();
      expect(standing).toHaveTextContent("harbor is in your list already.");
      expect(screen.queryByText("harbor is on your list.")).toBeNull();
      await userEvent.click(within(standing).getByRole("button", { name: "Open project harbor" }));
      await waitFor(() => { expect(screen.getByTestId("address")).toHaveTextContent("/projects/p1"); });
    });

    it("says which project the folder is inside of, and adds it on its own when asked", async () => {
      const reef: ProjectSummary = { id: "p9", name: "reef", path: "/work/reef", state: "ready" };
      const third: ProjectSummary = { id: "p4", name: "third", path: "/work/third", state: "ready" };
      addAnswer = ({ own }) => (own === true ? { project: third, outcome: "added" } : { project: reef, outcome: "inside" });
      expect(await addThird()).toHaveTextContent("This folder is inside reef, a project that already has Nightshift.");
      await userEvent.click(screen.getByRole("button", { name: "Add it as its own project" }));
      await waitFor(() => { expect(posts).toContainEqual({ url: PROJECT_PATHS.add, body: { path: "/work/third", own: true } }); });
      expect(await screen.findByText("third is on your list.")).toBeInTheDocument();
    });

    it("puts the project the folder is inside of on the list before it opens it", async () => {
      const reef: ProjectSummary = { id: "p9", name: "reef", path: "/work/reef", state: "ready" };
      addAnswer = ({ path }) => ({ project: reef, outcome: path === reef.path ? "added" : "inside" });
      await addThird();
      await userEvent.click(screen.getByRole("button", { name: "Open project reef" }));
      await waitFor(() => { expect(posts).toContainEqual({ url: PROJECT_PATHS.add, body: { path: "/work/reef" } }); });
      await waitFor(() => { expect(screen.getByTestId("address")).toHaveTextContent("/projects/p9"); });
    });

    it("opens a listed folder from the picker instead of adding it", async () => {
      start();
      await userEvent.click(await screen.findByRole("button", { name: "Add a project" }));
      expect(await screen.findByText("In your list")).toBeInTheDocument();
      await userEvent.click(screen.getByRole("button", { name: "Open project harbor" }));
      await waitFor(() => { expect(screen.getByTestId("address")).toHaveTextContent("/projects/p1"); });
      expect(posts).toEqual([]);
    });
  });

  it("tells two projects of one name apart by the folder each is in, and copies a path whole", async () => {
    const outer: ProjectSummary = { id: "p1", name: "tidewater", path: "/home/ana/oss/tidewater", state: "ready" };
    const inner: ProjectSummary = { id: "p2", name: "tidewater", path: "/home/ana/oss/tidewater/tidewater", state: "ready" };
    listed = { ...PROJECTS, home: "/home/ana", projects: [outer, inner] };
    start();
    expect(await screen.findByRole("button", { name: "oss/tidewater" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "tidewater/tidewater" })).toBeInTheDocument();
    const shown = screen.getByText("~/oss/tidewater");
    window.getSelection()?.selectAllChildren(shown);
    const setData = vi.fn();
    fireEvent.copy(shown, { clipboardData: { setData } });
    expect(setData).toHaveBeenCalledWith("text/plain", outer.path);
  });

  it("gives the focus back to the button that opened the folders once they are closed", async () => {
    start();
    const opener = await screen.findByRole("button", { name: "Add a project" });
    await userEvent.click(opener);
    await screen.findAllByTestId("folder-row");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    await waitFor(() => { expect(opener).toHaveFocus(); });
  });

  it("keeps a path typed before the listing arrives, and says plainly when that folder cannot be opened", async () => {
    let arrive: (answer: Response) => void = () => undefined;
    const late = new Promise<Response>((resolve) => { arrive = resolve; });
    stubFetch(({ url }) => {
      if (url === "/api/projects/folders") return late;
      if (url.startsWith("/api/projects/folders?path=")) return new Response(JSON.stringify({ error: "invalid-request", detail: "the folder /work/nope cannot be read" }), { status: 400 });
      if (url === "/api/agents") return json(NO_PLUGIN);
      if (url === "/api/plugin") return json({ installed: true, root: "/p", version: "0.53.0" });
      if (url === PROJECT_PATHS.overview) return json(NOTHING_ON);
      return json(listed);
    });
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Add a project" }));
    const box = await screen.findByRole("textbox", { name: /Folder/ });
    await userEvent.type(box, "/work/nope");
    arrive(json(FOLDERS));
    await screen.findAllByTestId("folder-row");
    expect(box).toHaveValue("/work/nope");
    await userEvent.click(screen.getByRole("button", { name: "Open" }));
    expect(await screen.findByText(/Nightshift cannot open that folder/)).toBeInTheDocument();
    expect(box).toHaveValue("/work/nope");
  });

  it("reads the listed folder again on Open, so one made since is there to pick", async () => {
    let entries: FolderListing["entries"] = FOLDERS.entries.slice(0, 1);
    stubFetch(({ url }) => {
      if (url.startsWith("/api/projects/folders")) return json({ ...FOLDERS, entries });
      if (url === "/api/agents") return json(NO_PLUGIN);
      if (url === "/api/plugin") return json({ installed: true, root: "/p", version: "0.53.0" });
      if (url === PROJECT_PATHS.overview) return json(NOTHING_ON);
      return json(listed);
    });
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Add a project" }));
    expect(await screen.findAllByTestId("folder-row")).toHaveLength(1);
    await userEvent.click(screen.getByRole("button", { name: "Open" }));
    expect(await screen.findAllByTestId("folder-row")).toHaveLength(1);
    entries = FOLDERS.entries;
    await userEvent.click(screen.getByRole("button", { name: "Open" }));
    await waitFor(() => { expect(screen.getAllByTestId("folder-row")).toHaveLength(2); });
  });

  it("sends a person to the agents screen when no agent can set a project up", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Set up Nightshift in fresh" }));
    await userEvent.click(await screen.findByRole("button", { name: "Set up in a chat with an agent instead" }));
    expect(await screen.findByText(/None of your agents has the Nightshift plugin yet/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Open the agents screen" })).toHaveAttribute("href", "/agents");
  });

  it("a project not set up completes setup from the screen", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Set up Nightshift in fresh" }));
    const dialog = await screen.findByRole("dialog");
    // The first day's choices are in view, each on its shipped value; the rest are one press away.
    for (const label of ["What the folder is", "How often the checks run"]) {
      expect(within(dialog).getByRole("combobox", { name: label })).toBeVisible();
    }
    expect(within(dialog).queryByRole("switch")).toBeNull();
    await userEvent.click(within(dialog).getByRole("button", { name: "More choices" }));
    const hours = await within(dialog).findByRole("textbox", { name: "How many hours such a shift runs" });
    expect(hours).toHaveValue("");
    await userEvent.click(within(dialog).getByRole("switch", { name: /Give each shift a folder of its own/ }));
    await userEvent.click(within(dialog).getByRole("switch", { name: /Remove folders whose work is finished/ }));
    await userEvent.type(hours, "4");
    await userEvent.click(within(dialog).getByRole("button", { name: "Set up" }));
    // Only what was changed is sent; the command keeps its shipped value for the rest.
    await waitFor(() => { expect(posts).toContainEqual({ url: "/api/projects/setup", body: { projectId: "p2", hours: 4, worktree: true, autoRemoveMergedWorktrees: false } }); });
    expect(await screen.findByText("fresh is set up and ready.")).toBeInTheDocument();
    await waitFor(() => { expect(screen.queryByRole("dialog")).not.toBeInTheDocument(); });
  });

  it("keeps the setup screen open with what the command said when a step refuses", async () => {
    setupAnswer = { done: false, said: "refuse setup scaffold refused (exit 2)" };
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Set up Nightshift in fresh" }));
    await userEvent.click(await screen.findByRole("button", { name: "Set up" }));
    expect(await screen.findByTestId("project-setup-refused")).toHaveTextContent("refuse setup scaffold refused (exit 2)");
    expect(screen.queryByText("fresh is set up and ready.")).not.toBeInTheDocument();
  });

  it("offers the projects the agents already worked in when the list is empty, and adds the ticked ones", async () => {
    listed = { listPath: PROJECTS.listPath, projects: [] };
    start();
    const found = await screen.findByTestId("found-projects");
    expect(found).toHaveTextContent("Projects you already work in");
    await userEvent.click(screen.getByRole("checkbox", { name: /keel/ }));
    await userEvent.click(screen.getByRole("button", { name: "Add selected" }));
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/projects/add", body: { path: "/work/harbor" } }]); });
  });

  it("shows the hint's shape while the agents' records are read, then what they hold", async () => {
    listed = { listPath: PROJECTS.listPath, projects: [] };
    let answer: (response: Response) => void = () => undefined;
    foundAnswer = () => new Promise<Response>((resolve) => { answer = resolve; });
    start();
    expect(await screen.findByTestId("found-projects-loading")).toBeInTheDocument();
    answer(json(FOUND));
    expect(await screen.findByTestId("found-projects")).toHaveTextContent("keel");
    expect(screen.queryByTestId("found-projects-loading")).not.toBeInTheDocument();
  });

  it("says so when it cannot look for the projects", async () => {
    listed = { listPath: PROJECTS.listPath, projects: [] };
    foundAnswer = () => new Response(JSON.stringify({ error: "internal" }), { status: 500 });
    start();
    expect(await screen.findByText("Could not look for the projects you already work in.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Try again" })).toBeInTheDocument();
  });

  it("offers nothing found once the list holds a project", async () => {
    start();
    await screen.findByText("harbor");
    expect(screen.queryByTestId("found-projects")).not.toBeInTheDocument();
  });

  it("adds the folder the box names, not the one listed below it", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Add a project" }));
    await screen.findAllByTestId("folder-row");
    const box = screen.getByRole("textbox", { name: /Folder/ });
    await userEvent.clear(box);
    await userEvent.type(box, "/work/pier");
    await userEvent.click(screen.getByRole("button", { name: "Add this folder" }));
    await waitFor(() => { expect(posts).toContainEqual({ url: "/api/projects/add", body: { path: "/work/pier" } }); });
  });

  describe("when a project is removed", () => {
    const openRemoval = async () => {
      start();
      await userEvent.click(await screen.findByRole("button", { name: "More for harbor" }));
      await userEvent.click(await screen.findByRole("menuitem", { name: "Remove project…" }));
      return screen.findByRole("dialog", { name: "Remove harbor" });
    };
    /** Chooses to delete the files too, once the dialog knows what they are. */
    const chooseFiles = async (dialog: HTMLElement) => {
      const files = within(dialog).getByRole("radio", { name: "Also delete its Nightshift files" });
      await waitFor(() => { expect(files).toBeEnabled(); });
      await userEvent.click(files);
    };

    it("takes it off the list and deletes nothing unless the person chooses that", async () => {
      const dialog = await openRemoval();
      expect(posts).toEqual([]);
      await userEvent.click(within(dialog).getByRole("button", { name: "Take it off the list" }));
      await waitFor(() => { expect(posts).toEqual([{ url: PROJECT_PATHS.remove, body: { projectId: "p1" } }]); });
      expect(await screen.findByTestId("projects-notice")).toHaveTextContent("harbor is off your list. Its files stay where they are.");
    });

    it("deletes the folder the person was shown, on their own click, once the project's name is typed", async () => {
      const dialog = await openRemoval();
      await chooseFiles(dialog);
      expect(within(dialog).getByTestId("removal-details")).toHaveTextContent("/work/harbor/.nightshift");
      expect(within(dialog).getByText("Archived shifts: 5")).toBeInTheDocument();
      expect(within(dialog).getByText("Drafts: could not be counted")).toBeInTheDocument();
      const go = within(dialog).getByRole("button", { name: "Delete its Nightshift files" });
      const name = within(dialog).getByRole("textbox");
      expect(go).toBeDisabled();
      await userEvent.type(name, "harbo");
      expect(go).toBeDisabled();
      await userEvent.type(name, "r");
      await userEvent.click(go);
      await waitFor(() => { expect(posts).toEqual([{ url: REMOVAL_PATHS.purge, body: { projectId: "p1", records: "/work/harbor/.nightshift" } }]); });
      expect(clicked).toEqual([REMOVAL_PATHS.purge]);
      expect(await screen.findByTestId("projects-notice")).toHaveTextContent("harbor is off your list, and its Nightshift files");
    });

    it("keeps the choice when the deletion is refused, and says why and which shift to stop", async () => {
      const dialog = await openRemoval();
      await chooseFiles(dialog);
      await userEvent.type(within(dialog).getByRole("textbox"), "harbor");
      removalAnswer = { ...REMOVAL, atWork: [{ id: "lights", title: "Harbor lights" }] };
      purgeAnswer = () => json({ error: "ns-refused", why: "at-work", removal: removalAnswer }, 409);
      await userEvent.click(within(dialog).getByRole("button", { name: "Delete its Nightshift files" }));
      expect(await within(dialog).findByRole("alert")).toHaveTextContent("A shift is at work in this project, so nothing was deleted. Stop it first.");
      expect(within(dialog).getByRole("radio", { name: "Also delete its Nightshift files" })).toBeChecked();
      expect(within(dialog).getByRole("link", { name: "Harbor lights" })).toHaveAttribute("href", "/projects/p1/shifts/lights");
      expect(within(dialog).getByRole("button", { name: "Delete its Nightshift files" })).toBeDisabled();
    });

    it("says what could not be deleted, and goes on with the same folder", async () => {
      const left = "/work/harbor/.nightshift/worktrees/a";
      purgeAnswer = () => json({ deleted: REMOVAL.records, kept: [], left: [left] });
      const dialog = await openRemoval();
      await chooseFiles(dialog);
      await userEvent.type(within(dialog).getByRole("textbox"), "harbor");
      await userEvent.click(within(dialog).getByRole("button", { name: "Delete its Nightshift files" }));
      expect(await within(dialog).findByTestId("removal-left")).toHaveTextContent(left);
      expect(screen.queryByTestId("projects-notice")).toBeNull();
      await waitFor(() => { expect(within(dialog).getByRole("button", { name: "Delete what is left" })).toBeEnabled(); });
      await userEvent.click(within(dialog).getByRole("button", { name: "Delete what is left" }));
      await waitFor(() => { expect(posts).toHaveLength(2); });
      expect(posts[1]).toEqual(posts[0]);
    });

    it("offers a project whose folder is gone the list alone, and says why", async () => {
      removalAnswer = { ...REMOVAL, records: null, whyNot: "missing" };
      start();
      await userEvent.click(await screen.findByRole("button", { name: "Remove project…" }));
      const dialog = await screen.findByRole("dialog", { name: "Remove gone" });
      expect(await within(dialog).findByText("The project's folder is not there, so there is nothing to delete.")).toBeInTheDocument();
      expect(within(dialog).getByRole("radio", { name: "Also delete its Nightshift files" })).toBeDisabled();
      await userEvent.click(within(dialog).getByRole("button", { name: "Take it off the list" }));
      await waitFor(() => { expect(posts).toEqual([{ url: PROJECT_PATHS.remove, body: { projectId: "p3" } }]); });
    });
  });

  it("sorts by when a project was made and last changed, the newest first and one whose records do not say last", async () => {
    const fetched = globalThis.fetch;
    const none = { total: 0, link: "" };
    const on = (projectId: string, created: string | null, updated: string | null) => ({ projectId, running: [], openDecisions: none, openFindings: none, draftsWaiting: { drafts: 0, ideas: 0, orders: 0, link: "" }, plansWaiting: [], lastShift: null, settingsDamaged: false, computer: null, created, updated });
    const ready = (id: string, name: string): ProjectSummary => ({ id, name, path: `/work/${name}`, records: ".nightshift", state: "ready" });
    listed = { ...PROJECTS, projects: [ready("a", "attic"), ready("b", "bridge"), ready("c", "cellar")] };
    vi.stubGlobal("fetch", (input: RequestInfo | URL, init?: RequestInit) =>
      input === PROJECT_PATHS.overview
        ? Promise.resolve(Response.json({ projects: [on("a", null, null), on("b", "2026-01-01T08:00:00Z", "2026-12-20T08:00:00Z"), on("c", "2026-05-01T08:00:00Z", "2026-06-01T08:00:00Z")], unreadable: [] }))
        : fetched(input, init),
    );
    start();
    await userEvent.click(await screen.findByRole("radio", { name: "Table" }));
    const names = () => screen.getAllByRole("row").slice(1).map((row) => /attic|bridge|cellar/.exec(row.textContent)?.[0]);
    const by = async (words: string) => {
      await userEvent.click(screen.getByRole("button", { name: "Sort" }));
      await userEvent.click(await screen.findByRole("menuitem", { name: words }));
    };
    await by("Created");
    await waitFor(() => { expect(names()).toEqual(["cellar", "bridge", "attic"]); });
    await by("Updated");
    await waitFor(() => { expect(names()).toEqual(["bridge", "cellar", "attic"]); });
    await by("Ascending");
    await waitFor(() => { expect(names()).toEqual(["cellar", "bridge", "attic"]); });
  });

  it("says on a project's card what runs, what waits for the person and which plans are ready", async () => {
    const fetched = globalThis.fetch;
    vi.stubGlobal("fetch", (input: RequestInfo | URL, init?: RequestInit) =>
      input === "/api/projects/overview"
        ? Promise.resolve(Response.json({ projects: [{ projectId: "p1", running: [{ shift: "Harbor lights", itemsDone: 2, items: 5, workingOn: "Wire it", lastActivityAt: null, link: "/projects/p1/shifts/lights" }], openDecisions: { total: 3, link: "/projects/p1?tab=decisions" }, openFindings: { total: 1, link: "/projects/p1?tab=findings" }, draftsWaiting: { drafts: 2, ideas: 1, orders: 1, link: "/projects/p1?tab=drafts" }, plansWaiting: [{ plan: "Tidy", link: "/projects/p1/plans/tidy" }], lastShift: null }], unreadable: [] }))
        : fetched(input, init),
    );
    start();
    const now = await screen.findByTestId("project-now");
    await waitFor(() => { expect(now).toHaveTextContent("Harbor lights is running · 2 of 5 done"); });
    expect(screen.getByRole("link", { name: "3 decisions wait for you" })).toHaveAttribute("href", "/projects/p1?tab=decisions");
    expect(screen.getByRole("link", { name: "1 open finding" })).toHaveAttribute("href", "/projects/p1?tab=findings");
    expect(screen.getByRole("link", { name: "1 planned shift waiting" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "4 drafts waiting" })).toHaveAttribute("href", "/projects/p1?tab=drafts");
  });

  it.each<{ says: string; computer?: Omit<ComputerFigures, "disk"> | null; line: string | null }>([
    { says: "says what the running shifts of a project use of the computer, and leads there", computer: { memory: 2 * 1024 ** 3, processor: 0.3, agents: 3 }, line: "2 GB · 0.3 cores · 3 agents" },
    { says: "leaves out a figure that could not be read", computer: { memory: null, processor: 0.3, agents: 1 }, line: "0.3 cores · 1 agent" },
    { says: "has no line without a running shift", computer: null, line: null },
    { says: "has no line with a core that does not tell", line: null },
  ])("$says", async ({ computer, line }) => {
    const fetched = globalThis.fetch;
    const none = { total: 0, link: "" };
    const project = { projectId: "p1", running: [], openDecisions: none, openFindings: none, draftsWaiting: { drafts: 1, ideas: 0, orders: 0, link: "" }, plansWaiting: [], lastShift: null, settingsDamaged: false, ...(computer === undefined ? {} : { computer }) };
    vi.stubGlobal("fetch", (input: RequestInfo | URL, init?: RequestInit) => (input === PROJECT_PATHS.overview ? Promise.resolve(Response.json({ projects: [project], unreadable: [] })) : fetched(input, init)));
    start();
    const now = await screen.findByTestId("project-now");
    const links = within(now).getAllByRole("link").map((link) => [link.textContent, link.getAttribute("href")]);
    expect(links).toEqual([...(line === null ? [] : [[line, projectComputerPath("p1")]]), ["1 draft waiting", "/projects/p1?tab=drafts"]]);
  });

  it.each<{ says: string; computer: Omit<ComputerFigures, "disk"> | null; shown: string; hidden: string }>([
    { says: "shows in the table what the last shift used while none runs", computer: null, shown: "8 GB · 4 cores · 2 agents", hidden: "2 GB · 1 core · 1 agent" },
    { says: "shows in the table what runs now over what the last shift used", computer: { memory: 2 * 1024 ** 3, processor: 1, agents: 1 }, shown: "2 GB · 1 core · 1 agent", hidden: "8 GB · 4 cores · 2 agents" },
  ])("$says", async ({ computer, shown, hidden }) => {
    const fetched = globalThis.fetch;
    const none = { total: 0, link: "" };
    const project = { projectId: "p1", running: [], openDecisions: none, openFindings: none, draftsWaiting: { drafts: 0, ideas: 0, orders: 0, link: "" }, plansWaiting: [], lastShift: null, settingsDamaged: false, computer };
    const highest = { memory: 8 * 1024 ** 3, processor: 4, disk: null, agents: 2 };
    const shifts = [{ shiftId: "begun", title: "Begun", now: null, highest: null, lastAt: null }, { shiftId: "last", title: "Last", now: null, highest, lastAt: 1 }];
    vi.stubGlobal("fetch", (input: RequestInfo | URL, init?: RequestInit) => {
      if (input === PROJECT_PATHS.overview) return Promise.resolve(Response.json({ projects: [project], unreadable: [] }));
      if (input === "/api/projects/p1/computer-use") return Promise.resolve(Response.json({ shifts }));
      return fetched(input, init);
    });
    start();
    await userEvent.click(await screen.findByRole("radio", { name: "Table" }));
    expect(await screen.findByRole("link", { name: shown })).toHaveAttribute("href", projectComputerPath("p1"));
    expect(screen.queryByRole("link", { name: hidden })).toBeNull();
    for (const nothing of ["0 decisions wait for you", "0 open findings", "0 planned shifts waiting", "0 drafts waiting"]) expect(screen.getByRole("link", { name: nothing })).toHaveTextContent("0");
  });

  describe("how much room a project's Nightshift folder takes", () => {
    const measured = (over: Partial<ProjectStorage> = {}): ProjectStorage => ({
      state: "measured",
      bytes: 320_000_000,
      at: 1_700_000_000_000,
      due: false,
      colour: "none",
      warnAt: 500,
      alertAt: 2000,
      parts: { worktrees: 0, build: 0, logs: 0, records: 320_000_000 },
      trees: [],
      gives: [],
      ...over,
    });
    const urlOf = (input: RequestInfo | URL): string => (typeof input === "string" ? input : input instanceof URL ? input.href : input.url);
    const answerStorage = (read: () => ProjectStorage | Promise<Response>) => {
      const fetched = globalThis.fetch;
      vi.stubGlobal("fetch", (input: RequestInfo | URL, init?: RequestInit) => {
        if (!urlOf(input).endsWith("/storage")) return fetched(input, init);
        const answer = read();
        return answer instanceof Promise ? answer : Promise.resolve(Response.json(answer));
      });
    };
    const cardOf = async () => {
      start();
      const card = (await screen.findByRole("button", { name: "More for harbor" })).closest("[data-testid='project-card']");
      if (!(card instanceof HTMLElement)) throw new Error("harbor has no card");
      return card;
    };

    it("shows a small project's size as a quiet line, with no badge", async () => {
      answerStorage(() => measured());
      const card = await cardOf();
      expect(await within(card).findByRole("link", { name: "320 MB used" })).toHaveAttribute("href", "/projects/p1?tab=health&part=tidy#storage");
      expect(within(card).queryByTestId("storage-badge")).toBeNull();
    });

    it("keeps the warning badge and still shows the size line", async () => {
      answerStorage(() => measured({ bytes: 600_000_000, colour: "warn", parts: { worktrees: 0, build: 0, logs: 0, records: 600_000_000 } }));
      const card = await cardOf();
      expect(await within(card).findByTestId("storage-badge")).toHaveTextContent("600 MB, over the warning limit");
      expect(within(card).getByRole("link", { name: "600 MB used" })).toBeInTheDocument();
    });

    it("keeps the alert badge and still shows the size line", async () => {
      answerStorage(() => measured({ bytes: 2_000_000_000, colour: "alert", parts: { worktrees: 0, build: 0, logs: 0, records: 2_000_000_000 } }));
      const card = await cardOf();
      expect(await within(card).findByTestId("storage-badge")).toHaveTextContent("2 GB, over the alert limit");
      expect(within(card).getByRole("link", { name: "2 GB used" })).toBeInTheDocument();
    });

    it("shows a skeleton while the size is being measured, never a 0, then the figure", async () => {
      let arrive: (answer: Response) => void = () => undefined;
      const late = new Promise<Response>((resolve) => { arrive = resolve; });
      answerStorage(() => late);
      const card = await cardOf();
      expect(await within(card).findByTestId("storage-size-pending")).toBeInTheDocument();
      expect(within(card).queryByText("0 bytes used")).toBeNull();
      expect(within(card).queryByRole("link", { name: /used/ })).toBeNull();
      arrive(Response.json(measured()));
      expect(await within(card).findByRole("link", { name: "320 MB used" })).toBeInTheDocument();
      expect(within(card).queryByTestId("storage-size-pending")).toBeNull();
    });

    it("still shows the size line when the warning is off", async () => {
      answerStorage(() => measured({ warnAt: 0, alertAt: 0, colour: "none" }));
      const card = await cardOf();
      expect(await within(card).findByRole("link", { name: "320 MB used" })).toBeInTheDocument();
      expect(within(card).queryByTestId("storage-badge")).toBeNull();
    });

    it("shows the same size in the table as on the card", async () => {
      answerStorage(() => measured());
      start();
      expect(await screen.findByRole("link", { name: "320 MB used" })).toBeInTheDocument();
      await userEvent.click(await screen.findByRole("radio", { name: "Table" }));
      expect(await screen.findByRole("columnheader", { name: "Storage" })).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "320 MB used" })).toBeInTheDocument();
      expect(screen.queryByTestId("project-card")).toBeNull();
    });
  });

  it("says which project could not be read, and where to look, while the others answer", async () => {
    const fetched = globalThis.fetch;
    vi.stubGlobal("fetch", (input: RequestInfo | URL, init?: RequestInit) =>
      input === "/api/projects/overview" ? Promise.resolve(Response.json({ projects: [], unreadable: [{ projectId: "p1", project: "harbor" }] })) : fetched(input, init),
    );
    start();
    expect(await screen.findByRole("link", { name: "Its records could not be read. See Health" })).toHaveAttribute("href", "/projects/p1?tab=health");
  });

  describe("with a project's records folder", () => {
    const harbor = (records: ProjectRecords | string, state: ProjectState = "ready"): ProjectSummary => ({ id: "p1", name: "harbor", path: "/work/harbor", records, state });
    const list = (project: ProjectSummary) => { listed = { ...PROJECTS, projects: [project] }; };
    const openFolder = async () => {
      start();
      await userEvent.click(await screen.findByRole("button", { name: "More for harbor" }));
      await userEvent.click(await screen.findByRole("menuitem", { name: "Storage location…" }));
      return screen.findByRole("dialog", { name: "Storage location of harbor" });
    };

    it("says what a new folder would change before it changes anything, and then changes it", async () => {
      list(harbor(KEPT));
      const dialog = await openFolder();
      expect(within(dialog).getByTestId("records-in-use")).toHaveTextContent("/work/harbor/.nightshift");
      await userEvent.type(within(dialog).getByRole("textbox"), "night-notes");
      await userEvent.click(within(dialog).getByRole("button", { name: "See what would happen" }));
      expect(await within(dialog).findByTestId("records-preview")).toHaveTextContent("/work/harbor/night-notes");
      const asked = { projectId: "p1", way: "move", folder: "night-notes" };
      expect(posts).toContainEqual({ url: PROJECT_PATHS.records, body: { ...asked, apply: false } });
      expect(posts).not.toContainEqual({ url: PROJECT_PATHS.records, body: { ...asked, apply: true } });

      const moved = harbor({ ...KEPT, folder: "/work/harbor/night-notes", name: "night-notes", chosenBy: "list" });
      list(moved);
      recordsAnswer = { done: true, project: moved };
      await userEvent.click(within(dialog).getByRole("button", { name: "Move the records" }));
      expect(await within(dialog).findByTestId("records-changed")).toHaveTextContent("night-notes");
      expect(posts).toContainEqual({ url: PROJECT_PATHS.records, body: { ...asked, apply: true } });
    });

    it("says what stands in the way of a change, and does not offer to make it", async () => {
      list(harbor(KEPT));
      recordsAnswer = { able: false, atWork: ["night"], said: "a shift is at work" };
      const dialog = await openFolder();
      await userEvent.type(within(dialog).getByRole("textbox"), "night-notes");
      await userEvent.click(within(dialog).getByRole("button", { name: "See what would happen" }));
      expect(await within(dialog).findByTestId("records-blocked")).toHaveTextContent(`The shift ${leftToRight("night")} is at work.`);
      expect(within(dialog).getByRole("button", { name: "Move the records" })).toBeDisabled();
    });

    it("keeps the reason on the screen when the change itself is refused", async () => {
      list(harbor(KEPT));
      const dialog = await openFolder();
      await userEvent.type(within(dialog).getByRole("textbox"), "night-notes");
      await userEvent.click(within(dialog).getByRole("button", { name: "See what would happen" }));
      await within(dialog).findByTestId("records-preview");
      recordsAnswer = { able: false, said: "something is already at night-notes" };
      await userEvent.click(within(dialog).getByRole("button", { name: "Move the records" }));
      expect(await within(dialog).findByTestId("records-blocked")).toHaveTextContent("something is already at night-notes");
      await waitFor(() => { expect(within(dialog).getAllByText(/something is already at night-notes/)).toHaveLength(1); });
      expect(within(dialog).queryByTestId("records-changed")).toBeNull();
    });

    it("goes back to a folder the project used before", async () => {
      list(harbor({ ...KEPT, before: ["/work/harbor/first"] }));
      const dialog = await openFolder();
      await userEvent.click(within(dialog).getByRole("radio", { name: /Use a folder that already holds records/ }));
      await userEvent.click(within(dialog).getByRole("button", { name: "See what would happen" }));
      await waitFor(() => { expect(posts).toContainEqual({ url: PROJECT_PATHS.records, body: { projectId: "p1", way: "use", folder: "/work/harbor/first", apply: false } }); });
    });

    it("says on the card which folder is not there, and leads to setting that one up", async () => {
      list(harbor(GONE, "records-gone"));
      start();
      const trouble = await screen.findByTestId("records-trouble");
      expect(trouble).toHaveTextContent("/drive/harbor");
      expect(within(trouble).getByRole("link", { name: "Set that folder up" })).toHaveAttribute("href", "/?setup=p1");
      await userEvent.click(within(trouble).getByRole("link", { name: "Set that folder up" }));
      expect(await screen.findByTestId("setup-folder-gone")).toHaveTextContent("/drive/harbor");
      expect(screen.getByRole("textbox", { name: "Storage location" })).toHaveValue("/drive/harbor");
    });

    it("offers records that a cut-short move left behind where they are, never a new empty folder", async () => {
      list(harbor({ ...GONE, before: ["/work/harbor/.nightshift"], trouble: { kind: "gone", said: "", command: "", left: "/work/harbor/.nightshift" } }, "records-gone"));
      start();
      const trouble = await screen.findByTestId("records-trouble");
      expect(within(trouble).queryByRole("link")).toBeNull();
      await userEvent.click(within(trouble).getByRole("button", { name: "Use them where they are" }));
      await waitFor(() => { expect(posts).toEqual([{ url: PROJECT_PATHS.records, body: { projectId: "p1", way: "use", folder: "/work/harbor/.nightshift", apply: false } }]); });
    });

    it("offers an earlier folder to go back to, and no move, when the one in use since is not there", async () => {
      list(harbor({ ...GONE, before: ["/work/harbor/.nightshift"] }, "records-gone"));
      start();
      const trouble = await screen.findByTestId("records-trouble");
      expect(trouble).toHaveTextContent("/work/harbor/.nightshift");
      expect(within(trouble).queryByRole("link")).toBeNull();
      expect(within(trouble).queryByRole("button", { name: "Move the records there" })).toBeNull();
      await userEvent.click(within(trouble).getByRole("button", { name: "Choose a folder" }));
      const dialog = await screen.findByRole("dialog");
      expect(within(dialog).queryByRole("radio", { name: /Rename or move this folder/ })).toBeNull();
      await userEvent.click(within(within(dialog).getByTestId("records-before")).getByRole("button"));
      expect(within(dialog).getByRole("textbox")).toHaveValue("/work/harbor/.nightshift");
    });

    it("uses the folder a waiting link leads to only on the person's own click", async () => {
      list(harbor({ ...KEPT, folder: "/shared/harbor", name: "/shared/harbor", chosenBy: "link", trouble: { kind: "unaccepted", said: "", command: "", left: null } }, "link-waits"));
      const catalog = start();
      const trouble = await screen.findByTestId("records-trouble");
      expect(trouble).toHaveTextContent("/shared/harbor");
      const asked = await catalog.execute({ key: "project.records.accept", args: { projectId: "p1", folder: "/shared/harbor" }, idempotencyKey: "an-agent" });
      expect(asked.status).toBe(RECEIPT_STATUSES.rejected);
      expect(posts).toEqual([]);
      await userEvent.click(within(trouble).getByRole("button", { name: "Use this folder" }));
      await waitFor(() => { expect(posts).toEqual([{ url: PROJECT_PATHS.acceptLink, body: { projectId: "p1", folder: "/shared/harbor" } }]); });
      expect(clicked).toEqual([PROJECT_PATHS.acceptLink]);
    });

    it("sends the folder typed in the setup, and leaves the choice to the command when it is not touched", async () => {
      list(harbor(KEPT, "not-set-up"));
      start();
      await userEvent.click(await screen.findByRole("button", { name: "Set up Nightshift in harbor" }));
      const dialog = await screen.findByRole("dialog");
      const folder = within(dialog).getByRole("textbox", { name: "Storage location" });
      expect(folder).toHaveValue(".nightshift");
      setupAnswer = { done: false, said: "refuse" };
      await userEvent.click(within(dialog).getByRole("button", { name: "Set up" }));
      await waitFor(() => { expect(posts).toEqual([{ url: PROJECT_PATHS.setup, body: { projectId: "p1" } }]); });
      await userEvent.clear(folder);
      await userEvent.type(folder, "night-notes");
      await waitFor(() => { expect(within(dialog).getByRole("button", { name: "Set up" })).toBeEnabled(); });
      await userEvent.click(within(dialog).getByRole("button", { name: "Set up" }));
      await waitFor(() => { expect(posts).toContainEqual({ url: PROJECT_PATHS.setup, body: { projectId: "p1", recordsFolder: "night-notes" } }); });
    });

    it("says beside the folder why it cannot be used, before anything is set up in it", async () => {
      list(harbor(KEPT, "not-set-up"));
      recordsAnswer = { able: false, to: "/work/harbor/src", said: "/work/harbor/src has other files in it", why: { key: "recordsFolderNotEmpty", values: { folder: "/work/harbor/src" } } };
      start();
      await userEvent.click(await screen.findByRole("button", { name: "Set up Nightshift in harbor" }));
      const dialog = await screen.findByRole("dialog");
      const folder = within(dialog).getByRole("textbox", { name: "Storage location" });
      await userEvent.clear(folder);
      await userEvent.type(folder, "src");
      await waitFor(() => { expect(folder).toHaveAccessibleDescription(/\/work\/harbor\/src.* is not empty/); });
      expect(within(dialog).getByRole("button", { name: "Set up" })).toBeDisabled();
      expect(posts.map((post) => post.url)).not.toContain(PROJECT_PATHS.setup);
    });

    it("works with a core that only names the folder, and offers no change it cannot make", async () => {
      list(harbor(".nightshift"));
      start();
      await userEvent.click(await screen.findByRole("button", { name: "More for harbor" }));
      expect(await screen.findByRole("menuitem", { name: "Remove project…" })).toBeInTheDocument();
      expect(screen.queryByRole("menuitem", { name: "Storage location…" })).toBeNull();
    });
  });
});
