import type { Receipt } from "@contracts/catalog";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { SHIFT_ERROR_CODES } from "@contracts/shifts";
import { screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { ApiError, type ApiErrorCode } from "../api/client";
import { ActionCatalog } from "./catalog";
import { useReceiptProblem } from "./receipt-problem";

const Problem = ({ receipt }: Readonly<{ receipt: Receipt }>) => <p>{useReceiptProblem()(receipt)}</p>;

describe("the words for a shift action that did not go through", () => {
  it("gives the server's own reason, never the route", async () => {
    const catalog = new ActionCatalog(undefined, vi.fn());
    catalog.register({
      descriptor: { key: "plan.start", kind: ACTION_KINDS.preference, description: "starts the plan", arguments: NO_ARGUMENTS },
      run: () => {
        throw new ApiError(SHIFT_ERROR_CODES.actionFailed as ApiErrorCode, 409, "/api/projects/p1/shifts", undefined, "Codex has no Nightshift plugin.");
      },
    });
    const receipt = await catalog.execute({ key: "plan.start", args: {}, idempotencyKey: "1" });
    renderWithProviders(<Problem receipt={receipt} />);
    expect(await screen.findByText(/Codex has no Nightshift plugin\./)).toBeInTheDocument();
    expect(screen.queryByText(/\/api\//)).toBeNull();
  });
});
