import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { RecordFileLink } from "./RecordFileLink";
import { RecordFileProvider } from "./RecordFileWindow";
import { RecordReader } from "./RecordReader";

/** The level a window is drawn at, which decides what covers what. */
const levelOf = (dialog: HTMLElement): number => {
  const root = dialog.closest<HTMLElement>('[style*="--mb-z-index"]');
  return Number(root?.style.getPropertyValue("--mb-z-index"));
};

const Item = () => {
  const [open, setOpen] = useState<string | null>("item");
  return <RecordReader projectId="p1" openKey={open} onOpen={setOpen} entries={[{ key: "item", title: "The item", filePath: null, render: () => <RecordFileLink projectId="p1" path="receipts/architecture.md">architecture.md</RecordFileLink> }]} />;
};

describe("a record's file opened from another window", () => {
  beforeEach(() => { stubFetch(() => new Response("What the shift touches.")); });
  afterEach(() => vi.unstubAllGlobals());

  it("opens above the window its link is in, and Escape goes back to that window", async () => {
    renderWithProviders(<RecordFileProvider><Item /></RecordFileProvider>);
    const item = await screen.findByRole("dialog", { name: "The item" });
    await userEvent.click(within(item).getByRole("link", { name: "architecture.md" }));
    const file = await screen.findByRole("dialog", { name: "architecture.md" });
    expect(levelOf(file)).toBeGreaterThan(levelOf(item));
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByRole("dialog", { name: "architecture.md" })).toBeNull(); });
    expect(screen.getByRole("dialog", { name: "The item" })).toBeInTheDocument();
  });
});
