import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { Button } from "@mantine/core";
import { ConfirmButton } from "./ConfirmButton";
import { Section } from "./Section";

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

/** A list whose entries go a moment after the yes, as when the server answers, or at once. */
const Entries = ({ takes }: Readonly<{ takes: number }>) => {
  const [entries, setEntries] = useState(["first", "second"]);
  const remove = (entry: string) => { setEntries((held) => held.filter((each) => each !== entry)); };
  const answer = (entry: string) => {
    if (takes === 0) remove(entry);
    else setTimeout(() => { remove(entry); }, takes);
  };
  return (
    <Section title="Entries">
      {entries.map((entry) => <ConfirmButton key={entry} label="Remove" aria-label={`Remove ${entry}`} onConfirm={() => { answer(entry); }} />)}
    </Section>
  );
};

it.each([0, 50])("leaves the keyboard in the list an entry was removed from (after %i ms)", async (takes) => {
  const user = userEvent.setup();
  renderWithProviders(<Entries takes={takes} />);
  await user.click(screen.getByRole("button", { name: "Remove first" }));
  await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Remove" }));
  await waitFor(() => { expect(screen.queryByRole("button", { name: "Remove first" })).not.toBeInTheDocument(); });
  await waitFor(() => { expect(screen.getByRole("heading", { name: "Entries" }).closest("section")).toHaveFocus(); });
});

it("leaves the keyboard in the list when a button takes its own entry away without asking", async () => {
  const Notices = () => {
    const [notices, setNotices] = useState(["first", "second"]);
    return (
      <Section title="Notices">
        {notices.map((notice) => <Button key={notice} onClick={() => { setNotices((held) => held.filter((each) => each !== notice)); }}>{`Dismiss ${notice}`}</Button>)}
      </Section>
    );
  };
  renderWithProviders(<Notices />);
  await userEvent.click(screen.getByRole("button", { name: "Dismiss first" }));
  await waitFor(() => { expect(screen.getByRole("heading", { name: "Notices" }).closest("section")).toHaveFocus(); });
});
