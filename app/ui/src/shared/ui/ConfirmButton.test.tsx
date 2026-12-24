import { fireEvent, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { ConfirmButton } from "./ConfirmButton";

it("does it once when the button is pressed twice in a row, while the question fades out", async () => {
  const onConfirm = vi.fn();
  renderWithProviders(<ConfirmButton label="Delete" onConfirm={onConfirm} />, { asInBrowser: true });
  await userEvent.click(screen.getByRole("button", { name: "Delete" }));
  const question = await screen.findByRole("dialog", { hidden: true });
  const yes = within(question).getByRole("button", { name: "Delete", hidden: true });
  fireEvent.click(yes);
  fireEvent.click(yes);
  expect(onConfirm).toHaveBeenCalledTimes(1);
});
