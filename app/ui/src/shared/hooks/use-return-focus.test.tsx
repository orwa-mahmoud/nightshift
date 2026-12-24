import { Button, Select } from "@mantine/core";
import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import "./use-return-focus";

let finish: () => void = () => undefined;

/** Two controls that are out of reach while what was pressed is saved. */
const Form = () => {
  const [busy, setBusy] = useState(false);
  finish = () => { setBusy(false); };
  return (
    <main>
      <Button loading={busy} onClick={() => { setBusy(true); }}>Save</Button>
      <Select label="Model" data={["Fast", "Careful"]} searchable disabled={busy} onChange={() => { setBusy(true); }} />
      <Button>Other</Button>
    </main>
  );
};

/** What a browser does to the control that has the focus as it is disabled, and the test's document does not. */
const loseFocus = (control: HTMLElement) => {
  expect(control).toBeDisabled();
  control.blur();
  expect(document.body).toHaveFocus();
};

it("gives the focus back to a button once its press is carried out", async () => {
  renderWithProviders(<Form />);
  const save = screen.getByRole("button", { name: "Save" });
  await userEvent.click(save);
  loseFocus(save);
  act(() => { finish(); });
  await waitFor(() => { expect(save).toHaveFocus(); });
});

it("leaves the focus where the person moved it while the press was carried out", async () => {
  renderWithProviders(<Form />);
  const save = screen.getByRole("button", { name: "Save" });
  await userEvent.click(save);
  loseFocus(save);
  const other = screen.getByRole("button", { name: "Other" });
  await userEvent.click(other);
  act(() => { finish(); });
  await waitFor(() => { expect(save).toBeEnabled(); });
  expect(other).toHaveFocus();
});

it("does not open a list again after a choice in it was saved", async () => {
  renderWithProviders(<Form />);
  const model = screen.getByRole("combobox", { name: "Model" });
  await userEvent.click(model);
  await userEvent.click(await screen.findByRole("option", { name: "Fast" }));
  loseFocus(model);
  act(() => { finish(); });
  await waitFor(() => { expect(model).toBeEnabled(); });
  expect(screen.queryByRole("option", { name: "Fast" })).not.toBeInTheDocument();
});
