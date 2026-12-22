import type { DeliverySummary } from "@contracts/history";
import { i18n } from "@core/i18n";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { DeleteOriginals } from "./DeleteOriginals";

const summary = (folder: string, missing: string[] = []): DeliverySummary => ({ folder, path: `.nightshift/archive/history/shifts/${folder}.md`, title: folder, usage: null, records: `${folder}~${folder}`, completed: 1, covered: 1 - missing.length, missing, items: [] });
const candidate = (folder: string) => ({ path: `/w/.nightshift/archive/${folder}`, fingerprint: `fp-${folder}`, tracked: false, contents: [`/w/.nightshift/archive/${folder}/punch-list.md`] });

describe("deleting the originals of summarized shifts", () => {
  afterEach(async () => {
    await i18n.changeLanguage("en");
  });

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

  it("says why an original stays in the reader's language, a reason inside a reason too", async () => {
    await i18n.changeLanguage("ru");
    const words = { key: "keptWithShift", values: { shift: "night", why: { key: "keptOpenWork", values: {} } } };
    stubFetch(() => Response.json({ armed: null, candidates: [], protected: [{ path: "/w/.nightshift/archive/night", category: "filedShifts", why: "active", detail: "its filed shift night: it holds open work", words }] }));
    renderWithProviders(<DeleteOriginals projectId="p1" summaries={[summary("night")]} />);
    await userEvent.click(await screen.findByRole("button", { name: "Удалить исходные записи" }));
    const kept = await screen.findByTestId("original-kept");
    expect(kept).toHaveTextContent("Здесь есть незаконченная работа.");
    expect(kept).not.toHaveTextContent("it holds open work");
  });

  it("names the shift that runs by its title, and lets nothing be chosen until it ends", async () => {
    stubFetch(({ url }) =>
      url.endsWith("/shifts") ? Response.json({ projectId: "p1", shifts: [{ id: "2026-12-20-shift-1", title: "Tidy the logs" }] }) : Response.json({ armed: "2026-12-20-shift-1", candidates: [candidate("night")], protected: [] }),
    );
    renderWithProviders(<DeleteOriginals projectId="p1" summaries={[summary("night")]} />);
    await userEvent.click(await screen.findByRole("button", { name: "Delete original records" }));
    const dialog = within(await screen.findByRole("dialog"));
    expect(await dialog.findByText(/"Tidy the logs" is running/)).toBeInTheDocument();
    expect(dialog.getByRole("checkbox", { name: "night" })).toBeDisabled();
    expect(dialog.getByRole("button", { name: "See the files" })).toBeDisabled();
  });
});
