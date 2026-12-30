import type { ComputerSample, ComputerUse } from "@contracts/computer-use";
import type { ShiftDetail } from "@contracts/shifts";
import { SHIFT_STATES } from "@contracts/shifts";
import { MINUTE_MS } from "@core/time";
import { ActionCatalog } from "@shared/catalog/catalog";
import { MEASURES, type Measure, RECORDING_SETTING } from "@shared/computer-use/figures";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ruleSetting, settingsAnswer } from "../../../test/rule-settings";
import { emptyShift } from "../../../test/shift";
import { SHIFTS_PAGE_PATHS } from "./paths";
import { ShiftPage } from "./ShiftPage";

const TAB = "Computer use";
const MEBIBYTE = 1024 ** 2;
const START = Date.parse("2026-12-20T22:00:00Z");

const sample = (minute: number, over: Partial<ComputerSample> = {}): ComputerSample => ({
  at: START + minute * MINUTE_MS,
  memory: 512 * MEBIBYTE,
  processor: 0.5,
  disk: 40_000_000,
  agents: 1,
  insideSession: false,
  ...over,
});

const SAMPLES = [sample(0), sample(1, { memory: 2048 * MEBIBYTE, processor: 3.25, agents: 4 }), sample(2, { disk: 90_000_000 })];
const FINISHED: ComputerUse = {
  recording: true,
  now: null,
  highest: { memory: 2048 * MEBIBYTE, processor: 3.25, disk: 90_000_000, agents: 4 },
  limits: { memoryAtMost: false, memoryInPart: false, recordsOnly: false },
  samples: SAMPLES,
  computer: { memory: 16 * 1024 * MEBIBYTE, cores: 10 },
};
const NOTHING: ComputerUse = { ...FINISHED, highest: null, samples: [] };

const WORKED: Partial<ShiftDetail> = { time: { workingSeconds: 120, pausedSeconds: 0 } };
const FINISHED_SHIFT = emptyShift("night", WORKED);
const RUNNING_SHIFT = emptyShift("night", { ...WORKED, state: SHIFT_STATES.armed });

const RECORDING = ruleSetting(RECORDING_SETTING, { value: false, source: "project", project: false });

/** The page of a shift whose core answers `use` for what it uses of the computer. */
const open = (shift: ShiftDetail, use: () => Response, section = "?section=computer") => {
  stubFetch(({ url }) => {
    if (url.endsWith("/shifts/night/computer-use")) return use();
    if (url.endsWith("/shifts/night")) return Response.json(shift);
    if (url.endsWith("/running")) return Response.json({ running: [] });
    if (url.includes("/settings")) return Response.json(settingsAnswer([RECORDING, ruleSetting("shift.commit")]));
    return new Response(null, { status: 204 });
  });
  const catalog = new ActionCatalog();
  const router = createMemoryRouter([{ path: SHIFTS_PAGE_PATHS.shift, element: <ShiftPage /> }], { initialEntries: [`/projects/p1/shifts/night${section}`] });
  renderWithProviders(<RouterProvider router={router} />, { catalog });
  return catalog;
};

const rowOf = async (measure: Measure) => {
  const row = (await screen.findAllByTestId("computer-measure")).find((each) => each.dataset.measure === measure);
  if (row === undefined) throw new Error(`the page has no ${measure}`);
  return row;
};

describe("what a shift uses of the computer, on its page", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("keeps the highest figures and the line of the whole run once the shift is over", async () => {
    open(FINISHED_SHIFT, () => Response.json(FINISHED));
    expect(await rowOf("memory")).toHaveTextContent(/2 GB.*The computer has 16 GB/);
    expect(await rowOf("processor")).toHaveTextContent(/3\.3 cores.*The computer has 10 cores/);
    expect(await rowOf("disk")).toHaveTextContent("90 MB");
    expect(screen.getAllByTestId("computer-line").map((line) => line.dataset.measure)).toEqual([...MEASURES]);
    expect(screen.queryByText("Now")).toBeNull();
  });

  it("says beside a figure what it leaves out", async () => {
    open(FINISHED_SHIFT, () => Response.json({ ...FINISHED, limits: { memoryAtMost: true, memoryInPart: true, recordsOnly: true } }));
    const memory = await rowOf("memory");
    expect(memory).toHaveTextContent(/counted in each of them/);
    expect(memory).toHaveTextContent(/could not be read all the time/);
    expect(await rowOf("disk")).toHaveTextContent(/only its records are counted/);
    expect(await rowOf("processor")).not.toHaveTextContent(/counted in each|records/);
  });

  it("shows the figures of the running shift, and those of a chosen time with the keyboard", async () => {
    const newest = sample(3, { at: Date.now(), memory: 256 * MEBIBYTE });
    open(RUNNING_SHIFT, () => Response.json({ ...FINISHED, now: newest, samples: [...SAMPLES, newest] }));
    const memory = await rowOf("memory");
    expect(within(memory).getByText("Now")).toBeInTheDocument();
    expect(memory).toHaveTextContent("256 MB");
    const moment = screen.getByRole("slider", { name: "Time in the shift" });
    fireEvent.change(moment, { target: { value: "0" } });
    expect(memory).toHaveTextContent("512 MB");
    expect(memory).not.toHaveTextContent("256 MB");
    expect(moment).toHaveAttribute("aria-valuetext", expect.stringContaining("Memory: 512 MB"));
    fireEvent.blur(moment);
    expect(memory).toHaveTextContent("256 MB");
  });

  it("shows the first sample of a running shift, and that the processor's figure is still to come", async () => {
    const first = sample(0, { at: Date.now(), processor: null });
    open(RUNNING_SHIFT, () => Response.json({ ...FINISHED, now: first, highest: { memory: first.memory, processor: null, disk: first.disk, agents: 1 }, samples: [first] }));
    expect(await rowOf("memory")).toHaveTextContent("512 MB");
    expect(await rowOf("processor")).toHaveTextContent("The first figures show within a minute.");
    expect(screen.queryByText("Could not be read")).toBeNull();
  });

  it("says that a figure could not be read, and shows the others", async () => {
    const samples = SAMPLES.map((each) => ({ ...each, processor: null }));
    open(FINISHED_SHIFT, () => Response.json({ ...FINISHED, samples, highest: { memory: 2048 * MEBIBYTE, processor: null, disk: 90_000_000, agents: 4 } }));
    const processor = await rowOf("processor");
    expect(processor).toHaveTextContent("Could not be read");
    expect(within(processor).queryByTestId("computer-line")).toBeNull();
    expect(await rowOf("memory")).toHaveTextContent("2 GB");
  });

  it("says that the memory of agents inside one session cannot be told apart, only when some ran there", async () => {
    open(FINISHED_SHIFT, () => Response.json({ ...FINISHED, samples: [...SAMPLES, sample(3, { insideSession: true })] }));
    expect(await rowOf("agents")).toHaveTextContent(/their memory cannot be told apart/);
  });

  it("does not speak of sessions when every agent ran on its own", async () => {
    open(FINISHED_SHIFT, () => Response.json(FINISHED));
    expect(await rowOf("agents")).not.toHaveTextContent(/session/);
  });

  it("says that nothing was recorded of a shift from before, with no zeros", async () => {
    open(FINISHED_SHIFT, () => Response.json({ ...NOTHING, recording: false }));
    expect(await screen.findByText("Nothing was recorded of what this shift used of the computer.")).toBeInTheDocument();
    expect(screen.queryByTestId("computer-measure")).toBeNull();
  });

  it("says that the recording is off, and leads to its setting", async () => {
    open(RUNNING_SHIFT, () => Response.json({ ...NOTHING, recording: false }));
    expect(await screen.findByText("Recording is turned off for this shift.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Open the setting" }));
    const [setting, ...others] = await screen.findAllByTestId("rule-setting");
    expect(setting?.dataset.name).toBe(RECORDING_SETTING);
    expect(others).toEqual([]);
  });

  it("is not there with a core that has no such answer, and the rest of the page is", async () => {
    const catalog = open(FINISHED_SHIFT, () => Response.json({ error: "not-found" }, { status: 404 }), "");
    expect(await screen.findByRole("radio", { name: "What changed" })).toBeInTheDocument();
    await waitFor(() => { expect(screen.queryByRole("radio", { name: TAB })).toBeNull(); });
    expect(catalog.list().map((entry) => entry.key)).not.toContain("shift.computer-use");
  });

  it("fails alone when it cannot be read, and leaves the rest of the page as it is", async () => {
    open(FINISHED_SHIFT, () => Response.json({ error: "internal" }, { status: 500 }));
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "What changed" })).toBeInTheDocument();
  });

  it("gives an agent the same figures, and every sample only when it asks", async () => {
    const catalog = open(FINISHED_SHIFT, () => Response.json(FINISHED), "");
    await screen.findByRole("radio", { name: TAB });
    const { samples, ...figures } = FINISHED;
    expect((await catalog.execute({ key: "shift.computer-use", args: {}, idempotencyKey: "a" })).result).toEqual(figures);
    expect((await catalog.execute({ key: "shift.computer-use", args: { samples: true }, idempotencyKey: "b" })).result).toEqual({ ...figures, samples });
  });
});
