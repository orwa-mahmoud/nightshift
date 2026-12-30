import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { CatalogTable } from "./CatalogTable";

const ROWS = [{ id: "a", name: "First" }];
const List = ({ paged = false }: Readonly<{ paged?: boolean }>) => (
  <CatalogTable<(typeof ROWS)[number]> tableId="things" label="Things" rows={ROWS} rowKey={(row) => row.id} columns={[{ key: "name", header: "Name", accessor: (row) => row.name }]} card={(row) => <p>card of {row.name}</p>} toolsIn="list" paged={paged} />
);

/** Makes every page as narrow as a phone. */
const onAPhone = () => {
  vi.stubGlobal("matchMedia", (query: string) => ({ matches: Number(/max-width:\s*([\d.]+)px/.exec(query)?.[1] ?? 0) >= 375, media: query, addEventListener: () => undefined, removeEventListener: () => undefined, addListener: () => undefined, removeListener: () => undefined }));
};

afterEach(() => { vi.unstubAllGlobals(); window.localStorage.clear(); });

it("opens a narrow list as cards, keeps its switch, and keeps the table once the person asked for it", async () => {
  onAPhone();
  const first = renderWithProviders(<MemoryRouter><List paged /></MemoryRouter>);
  expect(await screen.findByText("card of First")).toBeInTheDocument();
  const table = await screen.findByRole("radio", { name: "Table" });
  await userEvent.click(table);
  expect(within(await screen.findByRole("table")).getByText("First")).toBeInTheDocument();
  expect(screen.getByRole("radio", { name: "Cards" })).toBeInTheDocument();
  first.unmount();
  renderWithProviders(<MemoryRouter><List paged /></MemoryRouter>);
  expect(await screen.findByRole("table")).toBeInTheDocument();
});
