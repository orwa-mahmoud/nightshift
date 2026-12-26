import type { ProfileReach } from "@contracts/catalogs";
import { cleanup, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { TeammatesLack } from "./TeammatesLack";

const NIGHT = { catalog: "profiles", key: "night", title: "Night" };
const BRIEF = { catalog: "receipts", key: "brief", title: "Brief" };

describe("a profile teammates do not have", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("is copied on the person's click, with what it names, and says how the team gets it", async () => {
    let lacking: ProfileReach = { teammatesLack: [BRIEF, NIGHT] };
    const sent: unknown[] = [];
    stubFetch(({ method, body }) => {
      if (method === "POST") {
        sent.push(body);
        lacking = { teammatesLack: [] };
      }
      return Response.json(lacking);
    });
    renderWithProviders(<TeammatesLack projectId="p1" profile="night" />);
    expect(await screen.findByTestId("teammates-lack")).toHaveTextContent("Brief");
    expect(sent).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Copy it to the project" }));
    expect(await screen.findByRole("status")).toHaveTextContent("committed and pushed");
    expect(sent).toEqual([{ profile: "night" }]);
    expect(screen.queryByTestId("teammates-lack")).toBeNull();
  });

  it("keeps the offer, with the reason, when the copy was refused", async () => {
    stubFetch(({ method }) =>
      method === "POST" ? Response.json({ error: "catalog-refused", reason: "taken", detail: "" }, { status: 409 }) : Response.json({ teammatesLack: [NIGHT] }),
    );
    renderWithProviders(<TeammatesLack projectId="p1" profile="night" />);
    await userEvent.click(await screen.findByRole("button", { name: "Copy it to the project" }));
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    await waitFor(() => { expect(screen.getByRole("button", { name: "Copy it to the project" })).toBeEnabled(); });
  });
});
