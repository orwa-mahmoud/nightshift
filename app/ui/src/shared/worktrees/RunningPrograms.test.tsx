import { type Running, RUNNING_KINDS } from "@contracts/health";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { RunningActions } from "./RunningActions";
import { RunningPrograms } from "./RunningPrograms";

const SERVER: Running = { id: "7@1", kind: RUNNING_KINDS.program, name: "vite", worktree: "/w/a1", shiftId: "night", addresses: [{ at: "127.0.0.1:3000", url: "http://127.0.0.1:3000/" }] };
const DATABASE: Running = { ...SERVER, id: "8@1", name: "postgres", addresses: [{ at: "127.0.0.1:5432", url: null }] };
const AGENT: Running = { ...SERVER, id: "9@1", kind: RUNNING_KINDS.agent, name: "claude", addresses: [] };

/** Shows the three, on a computer where a program closes only when it is ended at once. */
const open = (asksFirst: boolean) => {
  const sent: unknown[] = [];
  stubFetch(({ body }) => {
    sent.push(body);
    const { id, force } = body as { id: string; force: boolean };
    return Response.json({ refused: force ? null : id, running: [] });
  });
  renderWithProviders(<><RunningActions /><RunningPrograms projectId="p1" running={[SERVER, DATABASE, AGENT]} asksFirst={asksFirst} /></>);
  return sent;
};

describe("what runs from a worktree", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("opens only what a browser shows, and offers to shut down only a program", async () => {
    open(false);
    const [server, database, agent] = await screen.findAllByTestId("running");
    expect(within(server ?? document.body).getByRole("link")).toHaveAttribute("href", "http://127.0.0.1:3000/");
    expect(within(database ?? document.body).queryByRole("link")).toBeNull();
    expect(within(database ?? document.body).getAllByRole("button")).toHaveLength(1);
    expect(within(agent ?? document.body).queryAllByRole("button")).toEqual([]);
  });

  it("shows the processes of one application once, with their number, and each program for itself", async () => {
    const browser: Running = { ...SERVER, id: "10@1", kind: RUNNING_KINDS.other, name: "Google Chrome", addresses: [] };
    renderWithProviders(<RunningPrograms projectId="p1" running={[browser, { ...browser, id: "11@1" }, { ...browser, id: "12@1" }, SERVER, { ...SERVER, id: "13@1" }]} asksFirst={false} />);
    const rows = await screen.findAllByTestId("running");
    expect(rows).toHaveLength(3);
    expect(rows[0]).toHaveTextContent(/Google Chrome × 3/);
  });

  it("asks before it shuts one down while the shift is at work, and ends one that did not close only at a second yes", async () => {
    const sent = open(true);
    await userEvent.click(await screen.findByRole("button", { name: /Shut down.*vite/ }));
    const question = await screen.findByRole("dialog");
    expect(sent).toEqual([]);
    await userEvent.click(within(question).getByRole("button", { name: "Shut down" }));
    await userEvent.click(await screen.findByRole("button", { name: "End it now" }));
    await waitFor(() => { expect(sent).toEqual([{ id: "7@1", force: false }, { id: "7@1", force: true }]); });
  });
});
