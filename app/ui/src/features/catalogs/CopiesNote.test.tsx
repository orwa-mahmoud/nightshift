import { type CatalogCopy, COPY_FATES, COPY_KINDS } from "@contracts/catalogs";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { CopiesNote } from "./CopiesNote";

const copy = (projectId: string, over: Partial<CatalogCopy> = {}): CatalogCopy => ({ projectId, id: "gates/lint", catalog: "gates", kind: COPY_KINDS.entry, title: "Lint", location: `/work/${projectId}/lint.md`, fate: COPY_FATES.shared, forTeam: false, ...over });

const serve = (copies: readonly CatalogCopy[]) => {
  const sent: unknown[] = [];
  let held = copies;
  stubFetch(({ url, method, body }) => {
    if (url === "/api/projects") return Response.json({ listPath: "", projects: ["harbor", "lake"].map((id) => ({ id, name: id, path: `/work/${id}`, state: "ready" })) });
    if (method === "POST") {
      sent.push(body);
      held = [];
    }
    return Response.json({ copies: held });
  });
  renderWithProviders(<CopiesNote />);
  return sent;
};
const look = async () => { await userEvent.click(within(await screen.findByTestId("copies-found")).getByRole("button")); };

describe("the copies projects hold", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("go only once the person says so, and the offer goes with them", async () => {
    const sent = serve([copy("harbor"), copy("lake"), copy("lake", { id: "gates/paths", kind: COPY_KINDS.folders, title: "~/checks", location: null })]);
    await look();
    await userEvent.click(await screen.findByRole("checkbox", { name: "harbor" }));
    expect(sent).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Remove 2 copies" }));
    await waitFor(() => { expect(sent).toEqual([{ copies: [{ projectId: "lake", id: "gates/lint" }, { projectId: "lake", id: "gates/paths" }] }]); });
    await waitFor(() => { expect(screen.queryByTestId("copies-found")).toBeNull(); });
  });

  it("are not chosen for the person where a team gets one through Git, and one that differs is named as staying", async () => {
    serve([copy("harbor", { forTeam: true }), copy("lake", { id: "gates/deploy", title: "Deploy", fate: COPY_FATES.own })]);
    await look();
    expect(await screen.findByRole("checkbox", { name: "harbor" })).not.toBeChecked();
    expect(screen.getByRole("button", { name: /^Remove/u })).toBeDisabled();
    expect(screen.getByTestId("project-own")).toHaveTextContent("Deploy");
    expect(screen.queryByRole("checkbox", { name: "lake" })).toBeNull();
  });

  it("are not offered when each one differs from what the others read", async () => {
    serve([copy("harbor", { fate: COPY_FATES.own })]);
    await waitFor(() => { expect(fetch).toHaveBeenCalled(); });
    expect(screen.queryByTestId("copies-found")).toBeNull();
  });
});
