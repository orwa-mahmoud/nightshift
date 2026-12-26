import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { DecisionFilterBar, type FilterOptions } from "./DecisionFilterBar";
import { DEFAULT_FILTERS, type DecisionFilters } from "./filters";

const OPTIONS: FilterOptions = { projects: [], shifts: [], items: [], people: [], labels: { priorities: [], tags: [] }, records: [], isRead: true };

it("keeps what is typed while a long list is still drawn for the words before", async () => {
  const asked: Partial<DecisionFilters>[] = [];
  /** Draws the list for the words last asked for. */
  let draw: () => void = () => undefined;
  const Page = () => {
    const [filters, setFilters] = useState(DEFAULT_FILTERS);
    const onChange = (change: Partial<DecisionFilters>) => {
      asked.push(change);
      draw = () => { setFilters((now) => ({ ...now, ...change })); };
    };
    return <DecisionFilterBar filters={filters} onChange={onChange} onSort={vi.fn()} onClear={() => { setFilters(DEFAULT_FILTERS); }} options={OPTIONS} showProject={false} />;
  };
  renderWithProviders(<Page />);
  await userEvent.click(screen.getByRole("button", { name: "Search" }));
  const box = screen.getByRole("textbox", { name: "Search" });
  await userEvent.type(box, "ab");
  await waitFor(() => { expect(asked).toEqual([{ words: "ab" }]); });
  await userEvent.type(box, "c");
  draw();
  await waitFor(() => { expect(asked.at(-1)).toEqual({ words: "abc" }); });
  expect(box).toHaveValue("abc");
});
