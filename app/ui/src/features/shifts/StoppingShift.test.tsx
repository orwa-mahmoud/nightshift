import { HTTP_STATUS } from "@contracts/api";
import { AGENT_ROLES, SHIFT_STATES, type ShiftDetail, type StillAtWork } from "@contracts/shifts";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { overviewOf } from "../../../test/agents";
import { NO_PERMISSIONS, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { PausedShift } from "./PausedShift";
import { StoppingShift } from "./StoppingShift";

const TWO_MINUTES_MS = 120_000;
const DEPLOY: StillAtWork = { agentId: null, conversation: null, command: "./deploy.sh staging", since: new Date(Date.now() - TWO_MINUTES_MS).toISOString() };

const stoppingWith = (stopping: readonly StillAtWork[]): ShiftDetail => emptyShift("night", { state: SHIFT_STATES.stopped, open: 1, stopping, role: AGENT_ROLES.coordinator });

const show = (shift: ShiftDetail) => {
  const sent: unknown[] = [];
  stubFetch(({ url, method, body }) => {
    if (url.includes("/permissions?")) return Response.json(NO_PERMISSIONS);
    if (method === "POST" && url === "/api/projects/p1/shifts/night/stop") {
      sent.push(body);
      return Response.json({ outcome: "stopped", shiftId: "night" });
    }
    return url === "/api/agents" ? Response.json(overviewOf([])) : new Response(null, { status: HTTP_STATUS.notFound });
  });
  renderWithProviders(
    <MemoryRouter>
      <StoppingShift projectId="p1" shift={shift} />
      <PausedShift projectId="p1" shift={shift} />
    </MemoryRouter>,
  );
  return sent;
};

describe("a shift that is stopping", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("names the command it waits for, offers no Resume, and cuts the command off only after a yes", async () => {
    const sent = show(stoppingWith([DEPLOY]));
    const card = await screen.findByTestId("stopping-shift");
    expect(card).toHaveTextContent("./deploy.sh staging");
    expect(card).toHaveTextContent("2 min");
    expect(screen.queryByRole("button", { name: "Resume" })).toBeNull();
    await userEvent.click(within(card).getByRole("button", { name: "Stop now" }));
    const question = await screen.findByRole("dialog");
    expect(question).toHaveTextContent("./deploy.sh staging");
    expect(sent).toEqual([]);
    await userEvent.click(within(question).getByRole("button", { name: "Stop now" }));
    await vi.waitFor(() => { expect(sent).toEqual([{ now: true }]); });
  });

  it("offers no Stop now for a conversation only its person can interrupt", async () => {
    show(stoppingWith([{ ...DEPLOY, conversation: "claude" }]));
    expect(await screen.findByTestId("stopping-shift")).toHaveTextContent("./deploy.sh staging");
    expect(screen.queryByRole("button", { name: "Stop now" })).toBeNull();
  });

  it("can be resumed once everyone has left", async () => {
    show(emptyShift("night", { state: SHIFT_STATES.stopped, open: 1 }));
    expect(await screen.findByRole("button", { name: "Resume" })).toBeInTheDocument();
    expect(screen.queryByTestId("stopping-shift")).toBeNull();
  });
});
