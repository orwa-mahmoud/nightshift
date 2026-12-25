import { fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { FormsGoWith, GONE_WITH, useHeldWords } from "@shared/ui/held-words";
import { useState } from "react";
import { createMemoryRouter, Link, Outlet, RouterProvider, useSearchParams } from "react-router";
import { describe, expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { LeaveQuestion } from "./LeaveQuestion";

const Form = ({ label = "Words" }: Readonly<{ label?: string }>) => {
  const [words, setWords] = useState("");
  useHeldWords(words !== "");
  return <input aria-label={label} value={words} onChange={(event) => { setWords(event.currentTarget.value); }} />;
};

/** A page of two parts, with one box in the part and one beside it. */
const Parts = () => {
  const [params] = useSearchParams();
  return (
    <>
      <Link to="?section=log">Log</Link>
      {params.get("section") === null ? <Form label="In the part" /> : <p>The log</p>}
      <FormsGoWith value={GONE_WITH.page}>
        <Form label="Beside it" />
      </FormsGoWith>
    </>
  );
};

const show = (first = "/plan") => {
  const frame = (
    <>
      <LeaveQuestion />
      <Link to="/settings">Settings</Link>
      <Outlet />
    </>
  );
  const router = createMemoryRouter([{ element: frame, children: [{ path: "/", element: <p>Projects page</p> }, { path: "/plan", element: <Form /> }, { path: "/shift", element: <Parts /> }, { path: "/settings", element: <p>Settings page</p> }] }], { initialEntries: ["/", first] });
  renderWithProviders(<RouterProvider router={router} />);
  return router;
};

const LEAVE = "Close without saving";

describe("leaving a page whose form holds words that are not saved", () => {
  it("asks on Back, keeps the words on a no, and goes back on a yes", async () => {
    const user = userEvent.setup();
    const router = show();
    await user.type(screen.getByLabelText("Words"), "Half a thought");
    void router.navigate(-1);
    await user.click(await screen.findByRole("button", { name: "Cancel" }));
    await waitFor(() => { expect(screen.queryByRole("button", { name: LEAVE })).not.toBeInTheDocument(); });
    expect(screen.getByLabelText("Words")).toHaveValue("Half a thought");
    expect(router.state.location.pathname).toBe("/plan");
    void router.navigate(-1);
    await user.click(await screen.findByRole("button", { name: LEAVE }));
    expect(await screen.findByText("Projects page")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: LEAVE })).not.toBeInTheDocument();
  });

  it("asks on a link and before the tab closes, and only while there are words", async () => {
    const user = userEvent.setup();
    show();
    const words = screen.getByLabelText("Words");
    expect(fireEvent(window, new Event("beforeunload", { cancelable: true }))).toBe(true);
    await user.type(words, "Half a thought");
    expect(fireEvent(window, new Event("beforeunload", { cancelable: true }))).toBe(false);
    await user.click(screen.getByRole("link", { name: "Settings" }));
    await user.click(await screen.findByRole("button", { name: "Cancel" }));
    await user.clear(words);
    await user.click(screen.getByRole("link", { name: "Settings" }));
    expect(await screen.findByText("Settings page")).toBeInTheDocument();
  });
  it("asks on a change of part only for the words that part holds", async () => {
    const user = userEvent.setup();
    show("/shift");
    await user.type(screen.getByLabelText("Beside it"), "To the shift");
    await user.type(screen.getByLabelText("In the part"), "Half a thought");
    await user.click(screen.getByRole("link", { name: "Log" }));
    await user.click(await screen.findByRole("button", { name: "Cancel" }));
    await user.clear(screen.getByLabelText("In the part"));
    await user.click(screen.getByRole("link", { name: "Log" }));
    expect(await screen.findByText("The log")).toBeInTheDocument();
    expect(screen.getByLabelText("Beside it")).toHaveValue("To the shift");
    await user.click(screen.getByRole("link", { name: "Settings" }));
    expect(await screen.findByRole("button", { name: LEAVE })).toBeInTheDocument();
  });
});
