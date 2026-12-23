import { Button, Menu } from "@mantine/core";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { Dialog } from "./Dialog";

const Card = ({ staysMounted }: Readonly<{ staysMounted: boolean }>) => {
  const [opened, setOpened] = useState(false);
  const close = () => { setOpened(false); };
  return (
    <>
      <Menu>
        <Menu.Target>
          <Button>More</Button>
        </Menu.Target>
        <Menu.Dropdown>
          <Menu.Item onClick={() => { setOpened(true); }}>Remove</Menu.Item>
        </Menu.Dropdown>
      </Menu>
      {(staysMounted || opened) && (
        <Dialog opened={opened} onClose={close} title="Remove it">
          <Button onClick={close}>Cancel</Button>
        </Dialog>
      )}
    </>
  );
};

describe("a dialog chosen from a menu", () => {
  it.each([{ staysMounted: true }, { staysMounted: false }])("leaves the keyboard on the menu's button once it is cancelled ($staysMounted)", async ({ staysMounted }) => {
    const user = userEvent.setup();
    renderWithProviders(<Card staysMounted={staysMounted} />);
    const more = screen.getByRole("button", { name: "More" });
    await user.click(more);
    await user.click(await screen.findByRole("menuitem", { name: "Remove" }));
    await user.click(await screen.findByRole("button", { name: "Cancel" }));
    await waitFor(() => { expect(more).toHaveFocus(); });
  });
});
