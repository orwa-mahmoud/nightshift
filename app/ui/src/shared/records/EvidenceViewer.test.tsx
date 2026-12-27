import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import type { EvidenceEntry } from "./evidence-entries";
import { EVIDENCE_VIEWS } from "./evidence-entries";
import { EvidenceViewer } from "./EvidenceViewer";

const picture = (path: string, label: string, item: string): EvidenceEntry => ({
  kind: EVIDENCE_VIEWS.picture,
  key: path,
  item,
  receiptId: path,
  file: { form: "image", label, path },
});

const pair: EvidenceEntry = {
  kind: EVIDENCE_VIEWS.pair,
  key: "login",
  item: "2. Keep the heading.",
  receiptId: "02-keep",
  before: { form: "image", label: "Login before", path: "02-keep/login-before.png" },
  after: { form: "image", label: "Login after", path: "02-keep/login-after.png" },
};

const clip: EvidenceEntry = {
  kind: EVIDENCE_VIEWS.clip,
  key: "run",
  item: "2. Keep the heading.",
  receiptId: "02-keep",
  file: { form: "clip", label: "the shift", path: "02-keep/run.mp4" },
};

const ENTRIES: readonly EvidenceEntry[] = [
  pair,
  picture("02-keep/export.png", "The export", "2. Keep the heading."),
  picture("02-keep/gone.png", "Gone", "2. Keep the heading."),
  clip,
];

const Page = ({ first = 0 }: Readonly<{ first?: number | null }>) => {
  const [open, setOpen] = useState<number | null>(first);
  return (
    <>
      <p>The receipt it opened from</p>
      <button type="button" onClick={() => { setOpen(0); }}>
        Open the first
      </button>
      <p data-testid="open-index">{open === null ? "closed" : String(open)}</p>
      <EvidenceViewer projectId="p1" shiftId="export-notes" entries={ENTRIES} openIndex={open} onOpen={setOpen} />
    </>
  );
};

describe("the evidence viewer", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("opens full screen with the name, the item and the place, steps with the buttons and the keys, zooms, and returns on Escape", async () => {
    stubFetch(() => new Response(null, { status: 200 }));
    renderWithProviders(<Page />);
    const viewer = await screen.findByTestId("evidence-viewer");
    expect(within(viewer).getByTestId("evidence-viewer-title")).toHaveTextContent(/^Login$/);
    expect(within(viewer).getByTestId("evidence-viewer-item")).toHaveTextContent("2. Keep the heading.");
    expect(within(viewer).getByTestId("evidence-place")).toHaveTextContent("1 of 4");
    await userEvent.click(within(viewer).getByRole("button", { name: "Zoom in" }));

    await userEvent.click(within(viewer).getByRole("button", { name: "Next" }));
    expect(within(viewer).getByTestId("evidence-place")).toHaveTextContent("2 of 4");
    expect(within(viewer).getByTestId("evidence-viewer-title")).toHaveTextContent("The export");
    expect(within(viewer).getByTestId("evidence-viewer-image").getAttribute("style")).toContain("scale(1)");

    await userEvent.keyboard("{ArrowRight}");
    expect(within(viewer).getByTestId("evidence-place")).toHaveTextContent("3 of 4");
    await userEvent.keyboard("{ArrowLeft}");
    expect(within(viewer).getByTestId("evidence-place")).toHaveTextContent("2 of 4");

    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByTestId("evidence-viewer")).toBeNull(); });
    expect(screen.getByTestId("open-index")).toHaveTextContent("closed");
    expect(screen.getByText("The receipt it opened from")).toBeInTheDocument();
  });

  it("shows before and after together, and zooms both as one", async () => {
    stubFetch(() => new Response(null, { status: 200 }));
    renderWithProviders(<Page />);
    const viewer = await screen.findByTestId("evidence-viewer");
    const pictures = () => within(viewer).getAllByTestId("evidence-viewer-image");
    expect(pictures().map((shown) => shown.getAttribute("src"))).toEqual([
      "/api/projects/p1/shifts/export-notes/images/02-keep/login-before.png",
      "/api/projects/p1/shifts/export-notes/images/02-keep/login-after.png",
    ]);
    await userEvent.click(within(viewer).getByRole("button", { name: "Zoom in" }));
    for (const shown of pictures()) expect(shown.getAttribute("style")).toContain("scale(1.25)");
  });

  it("still shows one side of a pair when the other side's file is missing", async () => {
    stubFetch(({ url }) => new Response(null, { status: url.includes("login-before") ? 404 : 200 }));
    renderWithProviders(<Page />);
    const viewer = await screen.findByTestId("evidence-viewer");
    const [before] = within(viewer).getAllByTestId("evidence-viewer-image");
    if (before === undefined) throw new Error("the picture before is missing");
    fireEvent.error(before);
    const [first, second] = within(viewer).getAllByTestId("evidence-side");
    if (first === undefined || second === undefined) throw new Error("a side is missing");
    expect(await within(first).findByTestId("evidence-viewer-problem")).toHaveTextContent("This file is not in the shift's records.");
    expect(within(second).getByTestId("evidence-viewer-image")).toHaveAttribute("alt", "Login after");
  });

  it("follows the eye in a right-to-left language: the left key goes on, the right key goes back", async () => {
    stubFetch(() => new Response(null, { status: 200 }));
    renderWithProviders(<Page first={1} />, { dir: "rtl" });
    await screen.findByTestId("evidence-viewer");
    await userEvent.keyboard("{ArrowLeft}");
    expect(screen.getByTestId("evidence-place")).toHaveTextContent("3 of 4");
    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByTestId("evidence-place")).toHaveTextContent("2 of 4");
  });

  it("says a missing file is missing, and still opens the next one", async () => {
    stubFetch(({ url }) => new Response(null, { status: url.includes("gone.png") ? 404 : 200 }));
    renderWithProviders(<Page first={2} />);
    const viewer = await screen.findByTestId("evidence-viewer");
    fireEvent.error(within(viewer).getByTestId("evidence-viewer-image"));
    expect(await within(viewer).findByTestId("evidence-viewer-problem")).toHaveTextContent("This file is not in the shift's records.");
    await userEvent.click(within(viewer).getByRole("button", { name: "Next" }));
    expect(await within(viewer).findByTestId("evidence-clip")).toHaveAttribute("src", "/api/projects/p1/shifts/export-notes/images/02-keep/run.mp4");
  });

  it("steps with a swipe when the picture is not zoomed", async () => {
    stubFetch(() => new Response(null, { status: 200 }));
    renderWithProviders(<Page first={1} />);
    const stage = await screen.findByTestId("evidence-stage");
    fireEvent.pointerDown(stage, { pointerId: 1, clientX: 200, clientY: 40 });
    fireEvent.pointerUp(stage, { pointerId: 1, clientX: 120, clientY: 40 });
    expect(screen.getByTestId("evidence-place")).toHaveTextContent("3 of 4");
  });
});
