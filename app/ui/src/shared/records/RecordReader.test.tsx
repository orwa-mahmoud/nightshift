import { TextInput } from "@mantine/core";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import type { ReaderSurface, RecordEntry } from "./RecordReader";
import { READER_SURFACES, RecordReader } from "./RecordReader";

const ENTRIES: readonly RecordEntry[] = ["First", "Second", "Third"].map((title, index) => ({
  key: `r${String(index + 1)}`,
  title,
  filePath: index === 1 ? null : `.nightshift/shifts/a/receipts/r${String(index + 1)}.md`,
  render: ({ full }) => (
    <div>
      <p>{`${title} record${full ? ", filling the screen" : ""}`}</p>
      <TextInput label={`Note on ${title}`} />
    </div>
  ),
}));

const ADDED: RecordEntry = { key: "r0", title: "New", filePath: null, render: () => <p>New record</p> };

const Page = ({ surface, first = "r1" }: Readonly<{ surface: ReaderSurface; first?: string | null }>) => {
  const [open, setOpen] = useState<string | null>(first);
  const [entries, setEntries] = useState(ENTRIES);
  return (
    <>
      <p>The page it opened from</p>
      <button type="button" onClick={() => { setOpen("r2"); }}>
        Open the second
      </button>
      <p data-testid="open-key">{open ?? "closed"}</p>
      <RecordReader projectId="p1" entries={entries} openKey={open} onOpen={setOpen} surface={surface} above={<button type="button" onClick={() => { setEntries([ADDED, ...ENTRIES]); }}>Add one before it</button>} />
    </>
  );
};

const placeOf = () => screen.getByTestId("record-place").textContent;

describe("the record reader", () => {
  it("moves through the list with the arrows and the left and right keys, shows the place, and returns to the page on Escape", async () => {
    renderWithProviders(<Page surface={READER_SURFACES.full} />);
    const full = await screen.findByRole("dialog", { name: "First" });
    expect(within(full).getByText("First record, filling the screen")).toBeInTheDocument();
    expect(placeOf()).toBe("1 of 3");
    expect(within(full).getByRole("button", { name: "Previous record" })).toBeDisabled();

    await userEvent.click(within(full).getByRole("button", { name: "Next record" }));
    expect(await screen.findByRole("dialog", { name: "Second" })).toBeInTheDocument();
    expect(placeOf()).toBe("2 of 3");

    await userEvent.keyboard("{ArrowRight}");
    expect(await screen.findByRole("dialog", { name: "Third" })).toBeInTheDocument();
    expect(placeOf()).toBe("3 of 3");
    await userEvent.keyboard("{ArrowRight}");
    expect(placeOf()).toBe("3 of 3");
    await userEvent.keyboard("{ArrowLeft}{ArrowLeft}");
    expect(await screen.findByRole("dialog", { name: "First" })).toBeInTheDocument();

    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    expect(screen.getByTestId("open-key")).toHaveTextContent("closed");
    expect(screen.getByText("The page it opened from")).toBeInTheDocument();
  });

  it("leaves the person where they read when another record is added before the open one", async () => {
    renderWithProviders(<Page surface={READER_SURFACES.full} />);
    const page = await screen.findByTestId("record-full");
    page.scrollTop = 400;
    await userEvent.click(screen.getByRole("button", { name: "Add one before it" }));
    expect(placeOf()).toBe("2 of 4");
    expect(page.scrollTop).toBe(400);
    await userEvent.click(screen.getByRole("button", { name: "Next record" }));
    expect(page.scrollTop).toBe(0);
  });

  it("leaves the arrow keys to a field the person is typing in", async () => {
    renderWithProviders(<Page surface={READER_SURFACES.full} />);
    await screen.findByRole("dialog", { name: "First" });
    await userEvent.type(screen.getByLabelText("Note on First"), "ab{ArrowLeft}{ArrowRight}{ArrowRight}");
    expect(placeOf()).toBe("1 of 3");
    expect(screen.getByLabelText("Note on First")).toHaveValue("ab");
  });

  it("follows the eye in a right-to-left language: the left key goes on, the right key goes back", async () => {
    renderWithProviders(<Page surface={READER_SURFACES.full} first="r2" />, { dir: "rtl" });
    await screen.findByRole("dialog", { name: "Second" });
    await userEvent.keyboard("{ArrowLeft}");
    expect(await screen.findByRole("dialog", { name: "Third" })).toBeInTheDocument();
    await userEvent.keyboard("{ArrowRight}{ArrowRight}");
    expect(await screen.findByRole("dialog", { name: "First" })).toBeInTheDocument();
  });

  it("opens as a dialog, fills the screen from there, and keeps Open the file one click away in both", async () => {
    renderWithProviders(<Page surface={READER_SURFACES.dialog} first={null} />);
    await userEvent.click(await screen.findByRole("button", { name: "Open the second" }));
    const dialog = await screen.findByRole("dialog", { name: "Second" });
    expect(within(dialog).getByText("Second record")).toBeInTheDocument();
    expect(within(dialog).queryByRole("link", { name: "Open the file" })).toBeNull();
    expect(screen.queryByTestId("record-place")).toBeNull();
    // The arrow keys belong to full view only.
    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByTestId("open-key")).toHaveTextContent("r2");

    await userEvent.click(within(dialog).getByRole("button", { name: "Full view" }));
    const full = await screen.findByTestId("record-full");
    expect(within(full).getByText("Second record, filling the screen")).toBeInTheDocument();
    await userEvent.keyboard("{ArrowRight}");
    expect(await screen.findByRole("dialog", { name: "Third" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Open the file" })).toHaveAttribute("href", "/api/projects/p1/record-files/.nightshift/shifts/a/receipts/r3.md");
    await userEvent.click(screen.getByRole("button", { name: "Back to the small view" }));
    expect(screen.queryByTestId("record-full")).toBeNull();
    expect(await screen.findByRole("dialog", { name: "Third" })).toBeInTheDocument();
  });

  it("gives the focus back to what opened it on Escape, after the record moved to full view and back", async () => {
    renderWithProviders(<Page surface={READER_SURFACES.dialog} first={null} />);
    const opener = await screen.findByRole("button", { name: "Open the second" });
    opener.focus();
    await userEvent.keyboard("{Enter}");
    const dialog = await screen.findByRole("dialog", { name: "Second" });
    within(dialog).getByRole("button", { name: "Full view" }).focus();
    await userEvent.keyboard("{Enter}");
    await screen.findByTestId("record-full");
    screen.getByRole("button", { name: "Back to the small view" }).focus();
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("dialog", { name: "Second" });

    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    await waitFor(() => { expect(opener).toHaveFocus(); });
  });
});
