import type { DeliverySummary } from "@contracts/history";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { DeleteOriginals } from "./DeleteOriginals";

const summary = (folder: string, missing: string[] = []): DeliverySummary => ({ folder, path: `.nightshift/archive/history/shifts/${folder}.md`, title: folder, usage: null, records: `${folder}~${folder}`, completed: 1, covered: 1 - missing.length, missing, items: [] });
const candidate = (folder: string) => ({ path: `/w/.nightshift/archive/${folder}`, fingerprint: `fp-${folder}`, tracked: false, contents: [`/w/.nightshift/archive/${folder}/punch-list.md`] });

describe("deleting the originals of summarized shifts", () => {
  it("names what a summary leaves out, and deletes only the shifts whose files the person confirmed", async () => {
    const sent: unknown[] = [];
    stubFetch(({ method, body }) => {
      if (method === "POST") {
        sent.push(body);
        return Response.json({ removed: [{ path: "/w/.nightshift/archive/night", bytes: 1, missing: false }], skipped: [], failed: [] });
      }
      return Response.json({ armed: null, candidates: ["night", "day", "dusk"].map(candidate), protected: [] });
    });
    renderWithProviders(<DeleteOriginals projectId="p1" summaries={[summary("night"), summary("day"), summary("dusk", ["2. Dim the lamp."])]} />);
    await userEvent.click(await screen.findByRole("button", { name: "Delete original records" }));
    const dialog = within(await screen.findByRole("dialog"));
    expect(await dialog.findByTestId("original-kept")).toHaveTextContent("2. Dim the lamp.");
    expect(dialog.getAllByRole("checkbox")).toHaveLength(2);
    await userEvent.click(dialog.getByRole("checkbox", { name: "night" }));
    await userEvent.click(dialog.getByRole("button", { name: "See the files" }));
    expect(dialog.getByTestId("originals-files")).toHaveTextContent("night/punch-list.md");
    expect(dialog.getByTestId("originals-files")).not.toHaveTextContent("day");
    expect(sent).toEqual([]);
    await userEvent.click(dialog.getByRole("button", { name: "Delete these files" }));
    await vi.waitFor(() => { expect(sent).toEqual([{ condensed: true, approved: [{ path: "/w/.nightshift/archive/night", fingerprint: "fp-night" }] }]); });
    expect(await dialog.findByTestId("originals-outcome")).toHaveTextContent("night");
  });
});
