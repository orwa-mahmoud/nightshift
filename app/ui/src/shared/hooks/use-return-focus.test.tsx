import { Button, Select } from "@mantine/core";
import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { useOpenerFocus } from "./use-return-focus";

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

/** A form that opens in place of its button and closes once its save is answered, beside a field of the page. */
const InPlace = () => {
  const [open, setOpen] = useState(false);
  const opener = useOpenerFocus(open);
  finish = () => { setOpen(false); };
  return (
    <>
      {open ? <input aria-label="Title" /> : <Button ref={opener} onClick={() => { setOpen(true); }}>Add</Button>}
      <input aria-label="Commands" />
    </>
  );
};

it("leaves a person writing in another field when a form closes late", async () => {
  renderWithProviders(<InPlace />);
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const commands = screen.getByRole("textbox", { name: "Commands" });
  await userEvent.type(commands, "npm run ");
  act(() => { finish(); });
  await screen.findByRole("button", { name: "Add" });
  await act(() => new Promise((resolve) => { setTimeout(resolve, 20); }));
  await userEvent.keyboard("lint");
  expect(commands).toHaveValue("npm run lint");
});

it("gives the focus back to the button of a form that closes with the focus in it", async () => {
  renderWithProviders(<InPlace />);
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  await userEvent.click(screen.getByRole("textbox", { name: "Title" }));
  act(() => { finish(); });
  await waitFor(() => { expect(screen.getByRole("button", { name: "Add" })).toHaveFocus(); });
});
