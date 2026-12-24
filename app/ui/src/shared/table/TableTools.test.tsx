import { fireEvent, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { SearchField } from "./TableTools";

const Search = () => {
  const [value, setValue] = useState("");
  return <SearchField label="Search" value={value} onChange={setValue} />;
};

it("keeps a search open when Escape only cancels a word being composed, and closes it on the next one", async () => {
  renderWithProviders(<Search />);
  await userEvent.click(screen.getByRole("button", { name: "Search" }));
  const field = screen.getByRole("textbox", { name: "Search" });
  await userEvent.type(field, "夜");
  fireEvent.keyDown(field, { key: "Escape", isComposing: true });
  expect(screen.getByRole("textbox", { name: "Search" })).toHaveValue("夜");
  fireEvent.keyDown(field, { key: "Escape" });
  expect(screen.queryByRole("textbox")).toBeNull();
});
