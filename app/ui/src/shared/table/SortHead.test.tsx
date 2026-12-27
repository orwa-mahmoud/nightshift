import { Table } from "@mantine/core";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { SortHead } from "./SortHead";
import { useRowOrder } from "./use-row-order";

const ROWS = [{ name: "tide", size: 9 }, { name: "ada", size: null }, { name: "moon", size: 10 }];

const Sizes = () => {
  const { rows, head } = useRowOrder(ROWS, { name: (row) => row.name, size: (row) => row.size });
  return (
    <Table>
      <Table.Thead><Table.Tr><SortHead head={head("name")}>Name</SortHead><SortHead head={head("size")}>Size</SortHead></Table.Tr></Table.Thead>
      <Table.Tbody>{rows.map((row) => <Table.Tr key={row.name}><Table.Td>{row.name}</Table.Td></Table.Tr>)}</Table.Tbody>
    </Table>
  );
};

const names = () => screen.getAllByRole("cell").map((cell) => cell.textContent);

it("keeps the rows as they come until a head is pressed, turns the order round on another press, and puts a row without a value last both ways", async () => {
  renderWithProviders(<Sizes />);
  expect(names()).toEqual(["tide", "ada", "moon"]);
  const size = screen.getByRole("columnheader", { name: "Size" });
  within(size).getByRole("button").focus();
  await userEvent.keyboard("{Enter}");
  expect(names()).toEqual(["tide", "moon", "ada"]);
  expect(size).toHaveAttribute("aria-sort", "ascending");
  await userEvent.keyboard("{Enter}");
  expect(names()).toEqual(["moon", "tide", "ada"]);
  expect(size).toHaveAttribute("aria-sort", "descending");
  await userEvent.click(screen.getByRole("button", { name: "Name" }));
  expect(names()).toEqual(["ada", "moon", "tide"]);
  expect(size).toHaveAttribute("aria-sort", "none");
});
