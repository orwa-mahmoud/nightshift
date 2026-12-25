import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

/** Opens a page's search from its icon, as a person does, and answers its field. */
export const openSearch = async (name: string): Promise<HTMLInputElement> => {
  await userEvent.click(await screen.findByRole("button", { name }));
  return screen.getByRole<HTMLInputElement>("textbox", { name });
};
