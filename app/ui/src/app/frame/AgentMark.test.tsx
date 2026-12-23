import { inOwnOrder } from "@core/direction";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { AgentMark } from "./AgentMark";

describe("the mark an agent's move leaves", () => {
  it("names the session that moved the screen and takes the screen back in one click", async () => {
    const done = vi.fn();
    const router = createMemoryRouter(
      [{ path: "*", element: <AgentMark move={{ by: { sessionId: "s1", title: "Which shifts ended?" }, previous: "/decisions?q=harbor" }} onDone={done} /> }],
      { initialEntries: ["/schedules"] },
    );
    renderWithProviders(
      <RouterProvider router={router} />,
    );
    expect(await screen.findByText(`The chat “${inOwnOrder("Which shifts ended?")}” changed the screen.`)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Take the screen back" }));
    expect(`${router.state.location.pathname}${router.state.location.search}`).toBe("/decisions?q=harbor");
    expect(done).toHaveBeenCalled();
  });
});
