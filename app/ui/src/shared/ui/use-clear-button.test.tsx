import { Select } from "@mantine/core";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { useClearButtons } from "./use-clear-button";

const Fields = () => {
  const [picked, setPicked] = useState<Readonly<Record<string, string | null>>>({ Agent: "Codex", Effort: "High" });
  const clearButton = useClearButtons();
  return (
    <>
      {Object.entries(picked).map(([name, value]) => (
        <Select key={name} label={name} data={["Codex", "High"]} value={value} onChange={(next) => { setPicked({ ...picked, [name]: next }); }} clearable clearButtonProps={clearButton(name)} />
      ))}
    </>
  );
};

it("empties one field of several from the keyboard, by a button named for that field, and stays in it", async () => {
  renderWithProviders(<Fields />);
  await userEvent.tab();
  expect(screen.getByRole("combobox", { name: "Agent" })).toHaveFocus();
  await userEvent.tab();
  expect(screen.getByRole("button", { name: "Clear Agent" })).toHaveFocus();
  await userEvent.keyboard("{Enter}");
  expect(screen.getByRole("combobox", { name: "Agent" })).toHaveValue("");
  expect(screen.getByRole("combobox", { name: "Effort" })).toHaveValue("High");
  expect(screen.queryByRole("button", { name: "Clear Agent" })).toBeNull();
  expect(screen.getByRole("combobox", { name: "Agent" })).toHaveFocus();
});
