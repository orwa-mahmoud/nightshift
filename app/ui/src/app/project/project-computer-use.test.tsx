import type { FigureLimits, ProjectComputerUse, ShiftComputerUse } from "@contracts/computer-use";
import type { ProjectHistory, UsageTotals } from "@contracts/history";
import { ActionCatalog } from "@shared/catalog/catalog";
import { COMPUTER_USE_EVERY_MS, type Measure, RECORDING_SETTING } from "@shared/computer-use/figures";
import { PROJECT_PATH, PROJECT_SHIFT_PATH, projectComputerPath, projectSettingPath, shiftComputerPath } from "@shared/project-tabs";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ProjectPage } from "./ProjectPage";

const VIEW = "Computer use";
const GIBIBYTE = 1024 ** 3;
const AT = Date.parse("2026-12-20T22:00:00Z");
const NOW = { memory: 3 * GIBIBYTE, processor: 2.5, agents: 4 };

const WHOLE: FigureLimits = { memoryAtMost: false, memoryInPart: false, recordsOnly: false };

const used = (shiftId: string, memory: number | null, over: Partial<ShiftComputerUse> = {}): ShiftComputerUse => ({
  shiftId,
  title: `The ${shiftId.replace(/^.*~/, "")} shift`,
  now: null,
  highest: { memory, processor: 1.5, disk: 40_000_000, agents: 2 },
  limits: WHOLE,
  firstAt: AT,
  lastAt: AT,
  ...over,
});

const RUNNING = used("night", 4 * GIBIBYTE, { now: { ...NOW, at: AT, disk: 40_000_000, insideSession: false } });
const UNREAD = used("2026-12-19~dusk", null);
const LARGEST = used("2026-12-18~dawn", 6 * GIBIBYTE);
const USE: ProjectComputerUse = {
  recording: true,
  now: NOW,
  disk: { bytes: 90_000_000, at: AT },
  shifts: [RUNNING, UNREAD, LARGEST],
  unrecorded: 0,
  since: AT,
  computer: { memory: 16 * GIBIBYTE, cores: 10 },
};

const TOTALS: UsageTotals = { workingSeconds: 60, pausedSeconds: null, pauses: [], input: 1, cacheWrite: null, cacheRead: null, output: 1, reasoning: null };
const HISTORY: ProjectHistory = {
  projectId: "p1", name: "harbor", indexPath: null, entries: [], summaries: [], condensed: null, subjects: [],
  usage: { total: TOTALS, byProject: [], byShift: [{ projectId: "p1", shift: "night", id: "night", title: null, filed: false, teammate: null, totals: TOTALS }], byModel: [], byTeammate: [], models: [], projects: [], teammates: [] },
};

/** The page of a project whose core answers `use` for what its shifts use of the computer. */
const open = (use: () => Response, { running = false, address = projectComputerPath("p1") } = {}) => {
  const asked: string[] = [];
  stubFetch(({ url }) => {
    asked.push(url);
    if (url === "/api/projects") return Response.json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
    if (url === "/api/projects/overview") return Response.json({ projects: [{ projectId: "p1", running: running ? [{ shift: "night" }] : [], openDecisions: { total: 0, link: "" }, openFindings: { total: 0, link: "" }, settingsDamaged: false }], unreadable: [] });
    if (url.endsWith("/computer-use")) return use();
    if (url.endsWith("/history")) return Response.json(HISTORY);
    return new Response(null, { status: 404 });
  });
  const catalog = new ActionCatalog();
  const router = createMemoryRouter(
    [
      { path: PROJECT_PATH, element: <ProjectPage /> },
      { path: PROJECT_SHIFT_PATH, element: <p>The shift</p> },
    ],
    { initialEntries: [address] },
  );
  renderWithProviders(<RouterProvider router={router} />, { catalog });
  const reads = () => asked.filter((url) => url.endsWith("/computer-use")).length;
  const shown = () => `${router.state.location.pathname}${router.state.location.search}`;
  return { catalog, reads, shown };
};

const tileOf = async (measure: Measure) => {
  const tile = (await screen.findAllByTestId("project-computer")).find((each) => each.dataset.measure === measure);
  if (tile === undefined) throw new Error(`the page has no ${measure}`);
  return tile;
};

const cardOf = async ({ shiftId }: ShiftComputerUse) => {
  const card = (await screen.findAllByTestId("computer-shift")).find((each) => each.dataset.shift === shiftId);
  if (card === undefined) throw new Error(`the list has no ${shiftId}`);
  return card;
};

describe("what a project uses of the computer, on its page", () => {
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    window.history.replaceState(null, "", "/");
  });

  it("shows the running shifts together against the computer, and the running one with what it uses now", async () => {
    open(() => Response.json(USE), { running: true });
    expect(await tileOf("memory")).toHaveTextContent(/3 GB.*The computer has 16 GB/);
    expect(await tileOf("processor")).toHaveTextContent(/2\.5 cores.*The computer has 10 cores/);
    expect(await tileOf("disk")).toHaveTextContent("90 MB");
    expect(await tileOf("agents")).toHaveTextContent("4");
    const running = await cardOf(RUNNING);
    expect(running).toHaveTextContent("4 GB");
    expect(running).toHaveTextContent("Now: 3 GB · 2.5 cores · 4 agents");
    expect(within(running).getByText("Running")).toBeInTheDocument();
    expect(within(await cardOf(LARGEST)).queryByText("Running")).toBeNull();
  });

  it("says that a sum could not be read, and shows the others", async () => {
    open(() => Response.json({ ...USE, now: { ...NOW, memory: null } }), { running: true });
    expect(await tileOf("memory")).toHaveTextContent("Could not be read");
    expect(await tileOf("processor")).toHaveTextContent("2.5 cores");
  });

  it("shows the most that one shift took, of each figure, while none is running", async () => {
    const busiest = used("2026-12-17~noon", 2 * GIBIBYTE, { highest: { memory: 2 * GIBIBYTE, processor: 7.5, disk: null, agents: 9 } });
    open(() => Response.json({ ...USE, now: null, shifts: [UNREAD, LARGEST, busiest] }));
    expect(await tileOf("memory")).toHaveTextContent(/6 GB.*Highest of one shift/);
    expect(await tileOf("processor")).toHaveTextContent(/7\.5 cores.*Highest of one shift/);
    expect(await tileOf("agents")).toHaveTextContent(/9.*Highest of one shift/);
  });

  it("shows no zeros when no shift is running, none was recorded and the disk is still being measured", async () => {
    open(() => Response.json({ ...USE, now: null, disk: null, shifts: [], unrecorded: 3, since: null }));
    for (const measure of ["memory", "processor", "agents"] as const) {
      const tile = await tileOf(measure);
      expect(tile).toHaveTextContent("No shift is running");
      expect(tile).not.toHaveTextContent("0");
    }
    expect(await tileOf("disk")).toHaveTextContent(/Being measured/);
    expect(screen.getByText(/3 shifts ran without recording/)).toBeInTheDocument();
  });

  it("tells how many shifts have no figures, and since when they are recorded", async () => {
    open(() => Response.json({ ...USE, unrecorded: 29 }));
    expect(await screen.findByText(/29 more shifts have no figures.*Dec 2[01], 2026/)).toBeInTheDocument();
  });

  it("marks the figures that are not all of it, each on its own shift", async () => {
    const shared = used("shared", 7 * GIBIBYTE, { limits: { ...WHOLE, memoryAtMost: true } });
    const inPart = used("part", 2 * GIBIBYTE, { limits: { ...WHOLE, memoryAtMost: true, memoryInPart: true } });
    const inPlace = used("place", GIBIBYTE, { limits: { ...WHOLE, recordsOnly: true } });
    open(() => Response.json({ ...USE, now: null, shifts: [shared, inPart, inPlace] }));
    expect(await cardOf(shared)).toHaveTextContent(/7 GB ?at most/);
    expect(await cardOf(inPart)).toHaveTextContent(/2 GB ?read only part of the time/);
    expect(await cardOf(inPlace)).toHaveTextContent(/40 MB ?records only/);
    expect(await cardOf(inPlace)).not.toHaveTextContent("at most");
    expect(await tileOf("memory")).toHaveTextContent(/7 GB.*at most/);
  });

  it("marks what the running shifts use now, when one of them counts shared memory in each program", async () => {
    const atMost = { ...RUNNING, limits: { ...WHOLE, memoryAtMost: true } };
    open(() => Response.json({ ...USE, now: { ...NOW, memoryAtMost: true }, shifts: [atMost] }), { running: true });
    expect(await tileOf("memory")).toHaveTextContent(/3 GB.*The computer has 16 GB.*at most/);
    expect(await tileOf("processor")).not.toHaveTextContent("at most");
    expect(await cardOf(atMost)).toHaveTextContent("Now: at most 3 GB · 2.5 cores · 4 agents");
  });

  it("reads an answer of an older core, which says nothing of what its figures leave out", async () => {
    const old = { ...LARGEST, limits: undefined, firstAt: undefined };
    open(() => Response.json({ ...USE, now: null, shifts: [old], unrecorded: undefined, since: undefined }));
    expect(await cardOf(LARGEST)).toHaveTextContent("6 GB");
    expect(screen.queryByText(/have no figures/)).toBeNull();
  });

  it("does not take a shift that has only just begun for one that could not be read", async () => {
    const begun = used("morning", null, { highest: null, lastAt: null });
    open(() => Response.json({ ...USE, now: null, shifts: [begun, LARGEST] }), { running: true });
    const card = await cardOf(begun);
    expect(card).toHaveTextContent("There are no figures of this shift.");
    expect(card).not.toHaveTextContent("Could not be read");
    expect(await tileOf("memory")).toHaveTextContent("No figures yet");
  });

  it("puts the shift that took the most on top once a figure is chosen, and one without that figure last", async () => {
    open(() => Response.json(USE));
    await cardOf(RUNNING);
    const order = () => screen.getAllByTestId("computer-shift").map((card) => card.dataset.shift);
    expect(order()).toEqual([RUNNING.shiftId, UNREAD.shiftId, LARGEST.shiftId]);
    await userEvent.click(screen.getByRole("button", { name: "Sort" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Memory" }));
    await waitFor(() => { expect(order()).toEqual([LARGEST.shiftId, RUNNING.shiftId, UNREAD.shiftId]); });
  });

  it("leads from a shift to its own figures", async () => {
    const page = open(() => Response.json(USE));
    await userEvent.click(within(await cardOf(LARGEST)).getByRole("button", { name: LARGEST.title }));
    expect(page.shown()).toBe(shiftComputerPath("p1", LARGEST.shiftId));
  });

  it("says that the recording is off, with the way to its setting, above what was recorded before", async () => {
    open(() => Response.json({ ...USE, recording: false, now: null, shifts: [LARGEST] }));
    expect(await cardOf(LARGEST)).toHaveTextContent("6 GB");
    expect(screen.getByText("Recording is turned off for this project.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Open the setting" })).toHaveAttribute("href", projectSettingPath("p1", RECORDING_SETTING));
  });

  it("leads to the setting when the recording is off and nothing was recorded", async () => {
    const page = open(() => Response.json({ ...USE, recording: false, now: null, shifts: [] }));
    await userEvent.click(await screen.findByRole("button", { name: "Open the setting" }));
    expect(page.shown()).toBe(projectSettingPath("p1", RECORDING_SETTING));
  });

  it("is not there with a core that has no such answer, and the rest of the usage is", async () => {
    open(() => Response.json({ error: "not-found" }, { status: 404 }));
    expect(await screen.findByRole("radio", { name: "By shift" })).toBeInTheDocument();
    await waitFor(() => { expect(screen.queryByRole("radio", { name: VIEW })).toBeNull(); });
    expect(screen.getByRole("radio", { name: "By shift" })).toBeChecked();
    expect(screen.queryByTestId("project-computer")).toBeNull();
  });

  it("opens Usage from an old History link that named a usage view", async () => {
    const page = open(() => Response.json(USE), { address: "/projects/p1?tab=history&by=computer" });
    expect(await screen.findByRole("radio", { name: VIEW })).toBeChecked();
    expect(page.shown()).toBe(projectComputerPath("p1"));
  });

  it.each([
    { running: true, says: "reads the figures again while a shift is running" },
    { running: false, says: "reads the figures once when none is" },
  ])("$says", async ({ running }) => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const page = open(() => Response.json(USE), { running });
    await tileOf("memory");
    const before = page.reads();
    await act(async () => { await vi.advanceTimersByTimeAsync(2 * COMPUTER_USE_EVERY_MS); });
    expect(page.reads() > before).toBe(running);
  });

  it("gives an agent the same figures and shows them", async () => {
    const page = open(() => Response.json(USE), { address: "/projects/p1?tab=usage" });
    await screen.findByRole("radio", { name: VIEW });
    expect((await page.catalog.execute({ key: "project.computer-use", args: {}, idempotencyKey: "a" })).result).toEqual(USE);
    await waitFor(() => { expect(page.shown()).toBe(projectComputerPath("p1")); });
  });
});
