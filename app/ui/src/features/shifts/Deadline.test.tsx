import { PERSON_CLICK_HEADER } from "@contracts/delegation";
import { AGENT_ROLES, SHIFT_PLACES, SHIFT_STATES } from "@contracts/shifts";
import { HOUR_MS, MINUTE_MS } from "@core/time";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { Deadline } from "./Deadline";
import { WaitingChanges } from "./WaitingChanges";

describe("a running shift's deadline", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("says how long is left, and the person's own click ends it later at once", async () => {
    const sent: { url: string; body: unknown; byPerson: boolean }[] = [];
    stubFetch(({ url, body, headers }) => {
      sent.push({ url, body, byPerson: headers.has(PERSON_CLICK_HEADER) });
      return Response.json({ outcome: "changed", shiftId: "night" });
    });
    const shift = emptyShift("night", { place: SHIFT_PLACES.live, role: AGENT_ROLES.coordinator, state: SHIFT_STATES.armed, deadline: new Date(Date.now() + 2 * HOUR_MS).toISOString() });
    renderWithProviders(<><Deadline shift={shift} /><WaitingChanges shift={shift} projectId="p1" /></>);
    expect(await screen.findByTestId("shift-deadline")).toHaveTextContent(/2 h.* left|1 h.* left/);
    await userEvent.click(screen.getByRole("button", { name: "Extend" }));
    const form = within(await screen.findByTestId("extend-shift"));
    await userEvent.clear(form.getByLabelText("Hours to add"));
    await userEvent.type(form.getByLabelText("Hours to add"), "3");
    await userEvent.click(form.getByRole("button", { name: "Extend" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/shifts/night/extend", body: { hours: 3 }, byPerson: true }]); });
    await waitFor(() => { expect(screen.queryByTestId("extend-shift")).toBeNull(); });
  });

  it("offers enough hours for a deadline that passed, and names a chosen time that is over too", async () => {
    const sent: unknown[] = [];
    stubFetch(({ body }) => {
      sent.push(body);
      return Response.json({ outcome: "changed", shiftId: "night" });
    });
    const deadline = Date.now() - 5.5 * HOUR_MS;
    const shift = emptyShift("night", { place: SHIFT_PLACES.live, role: AGENT_ROLES.coordinator, state: SHIFT_STATES.armed, deadline: new Date(deadline).toISOString() });
    renderWithProviders(<><Deadline shift={shift} /><WaitingChanges shift={shift} projectId="p1" /></>);
    await userEvent.click(await screen.findByRole("button", { name: "Extend" }));
    const form = within(await screen.findByTestId("extend-shift"));
    expect(form.getByText(/^The shift then ends/)).toBeInTheDocument();
    const extend = form.getByRole("button", { name: "Extend" });
    await userEvent.click(form.getByRole("radio", { name: "Pick a time" }));
    const onTheClock = (at: number) => new Date(at - new Date(at).getTimezoneOffset() * MINUTE_MS).toISOString().slice(0, 16);
    fireEvent.change(form.getByLabelText("New deadline"), { target: { value: onTheClock(deadline + HOUR_MS) } });
    expect(form.getByText(/has already passed\. Choose a time that is still to come\.$/)).toBeInTheDocument();
    expect(extend).toBeDisabled();
    await userEvent.click(form.getByRole("radio", { name: "Add hours" }));
    await userEvent.click(extend);
    await waitFor(() => { expect(sent).toEqual([{ hours: 7 }]); });
  });

  it("shows nothing for a shift with no deadline", () => {
    renderWithProviders(<Deadline shift={emptyShift("night", { state: SHIFT_STATES.armed })} />);
    expect(screen.queryByTestId("shift-deadline")).toBeNull();
  });
});
