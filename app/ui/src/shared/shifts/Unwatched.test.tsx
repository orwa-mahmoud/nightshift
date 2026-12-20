import { HTTP_STATUS } from "@contracts/api";
import { SHIFT_ERROR_CODES } from "@contracts/shifts";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { Unwatched } from "./Unwatched";

describe("a running shift nothing watches", () => {
  it("says why, tries again, and tells when it is watched", async () => {
    let tries = 0;
    stubFetch(({ url, method }) => {
      if (method !== "POST" || url !== "/api/projects/p1/shifts/night/watchman") return new Response(null, { status: HTTP_STATUS.notFound });
      tries += 1;
      return tries === 1 ? Response.json({ error: SHIFT_ERROR_CODES.actionFailed, detail: "the log is full" }, { status: HTTP_STATUS.conflict }) : Response.json({ outcome: "watched", shiftId: "night" });
    });
    const watched = vi.fn();
    renderWithProviders(<Unwatched projectId="p1" shiftId="night" reason="no watchman answered" onWatched={watched} />);
    expect(await screen.findByTestId("unwatched")).toHaveTextContent("no watchman answered");
    await userEvent.click(screen.getByRole("button", { name: "Turn the watchman on" }));
    expect(await screen.findByText(/the log is full/)).toBeInTheDocument();
    expect(watched).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Turn the watchman on" }));
    await vi.waitFor(() => { expect(watched).toHaveBeenCalledOnce(); });
  });
});
