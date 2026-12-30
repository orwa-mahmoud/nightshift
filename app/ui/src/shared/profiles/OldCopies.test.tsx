import type { ProfileReview } from "@contracts/catalogs";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it } from "vitest";
import { NO_CATALOGS, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { OldCopies } from "./OldCopies";

const change = { name: "checks", now: "per-item", after: "never" };
const target = { projectId: "p1", changes: [change], kept: [], ticked: false };
const BEFORE: ProfileReview = {
  profile: "monday",
  targets: [
    { ...target, kind: "plan", id: "lamp", title: "Lamp", kept: ["receipt"] },
    { ...target, kind: "plan", id: "tide", title: "Tide" },
    { ...target, kind: "running", id: "night", title: "Night" },
  ],
};
const PROFILE = { key: "monday", title: "Monday" };

let sent: unknown[];
let state: ProfileReview;

beforeEach(() => {
  sent = [];
  state = BEFORE;
  stubFetch(({ url, method, body }) => {
    if (!url.includes("/profile")) return Response.json({ ...NO_CATALOGS, projects: [] });
    if (method === "POST") {
      sent.push(body);
      state = { ...state, targets: state.targets.filter(({ id }) => id !== "lamp") };
    }
    return Response.json(state);
  });
});
afterEach(cleanup);

it("opens nothing by itself, ticks nothing, and applies the profile only where the person ticked", async () => {
  const user = userEvent.setup();
  renderWithProviders(<OldCopies projectId="p1" profile={PROFILE} />);
  const line = await screen.findByTestId("old-copies");
  expect(line).toHaveTextContent("2 plans");
  expect(line).toHaveTextContent("1 running shift");
  expect(screen.queryByRole("dialog")).toBeNull();
  await user.click(within(line).getByRole("button"));
  const dialog = await screen.findByRole("dialog");
  for (const box of within(dialog).getAllByRole("checkbox")) expect(box).not.toBeChecked();
  expect(within(dialog).getByRole("button", { name: "Apply" })).toBeDisabled();
  await user.click(within(dialog).getByRole("checkbox", { name: "Lamp" }));
  await user.click(within(dialog).getByRole("button", { name: "Apply to 1" }));
  await waitFor(() => { expect(sent).toEqual([{ targets: [{ projectId: "p1", kind: "plan", id: "lamp" }] }]); });
  await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
  await waitFor(() => { expect(screen.getByTestId("old-copies")).toHaveTextContent("1 plan and 1 running shift"); });
});

it("says nothing once no plan and no shift holds an older copy", async () => {
  state = { ...BEFORE, targets: [] };
  const asked = globalThis.fetch;
  renderWithProviders(<OldCopies projectId={null} profile={PROFILE} />);
  await waitFor(() => { expect(asked).toHaveBeenCalled(); });
  expect(screen.queryByTestId("old-copies")).toBeNull();
});
