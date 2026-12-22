import { API_PATHS } from "@contracts/api";
import type { CatalogFolder, CatalogFoldersResponse } from "@contracts/catalogs";
import { CATALOG_FOLDER_STANDINGS } from "@contracts/catalogs";
import type { RuleSettingChange } from "@contracts/plans";
import type { FolderListing } from "@contracts/projects";
import { PROJECT_PATHS } from "@contracts/projects";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { settingsAnswer } from "../../../test/rule-settings";
import { YourFolders } from "./YourFolders";

const HARBOR = "/home/me/work/harbor";
const LISTING: FolderListing = { path: HARBOR, parent: "/home/me/work", home: "/home/me", entries: [{ name: "checks", path: `${HARBOR}/checks`, hasNightshift: false }] };
const SETTING = "catalogs.gates.paths";

/** The folder as the server finds it: `checks` holds one entry, and nothing is at any other. */
const found = (folder: string): CatalogFolder =>
  folder === "checks"
    ? { folder, standing: CATALOG_FOLDER_STANDINGS.readable, entries: [{ key: "lint", title: "House lint", description: "our own linter" }], problems: [] }
    : { folder, standing: CATALOG_FOLDER_STANDINGS.missing, entries: [], problems: [] };

/** Opens the section for a project whose settings name `folders`, and records each change sent. */
const open = (folders: readonly string[]) => {
  let named = folders;
  const sent: RuleSettingChange[] = [];
  stubFetch(({ url, method, body }) => {
    if (url === API_PATHS.projects) return Response.json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: HARBOR, records: ".nightshift", state: "ready" }] });
    if (url.startsWith(PROJECT_PATHS.folders)) return Response.json(LISTING);
    if (method === "POST") {
      const change = body as RuleSettingChange;
      sent.push(change);
      if ("value" in change) named = change.value as readonly string[];
      return Response.json(settingsAnswer([]));
    }
    return Response.json({ setting: SETTING, folders: named.map(found), template: { setting: "catalogs.gates.template", file: null, found: true } } satisfies CatalogFoldersResponse);
  });
  renderWithProviders(<YourFolders catalog="gates" projectId="p1" project={null} />);
  return sent;
};

describe("a person's own catalog folders", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("adds a folder picked on the disk by its path in the project, shows its entries, and takes it off again", async () => {
    const sent = open([]);
    await userEvent.click(await screen.findByRole("button", { name: "Add a folder" }));
    await userEvent.click(within(await screen.findByTestId("folder-row")).getByRole("button", { name: "Add" }));
    expect(await screen.findByTestId("folder-entry")).toHaveTextContent("House lint · our own linter");
    expect(sent).toEqual([{ name: SETTING, value: ["checks"] }]);
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });

    await userEvent.click(screen.getByRole("button", { name: "Take checks off" }));
    await waitFor(() => { expect(sent.at(-1)).toEqual({ name: SETTING, value: [] }); });
    await waitFor(() => { expect(screen.queryByTestId("folder-entry")).toBeNull(); });
  });

  it("says when a folder is not there any more, and keeps it for the person to change", async () => {
    open(["~/gone"]);
    expect(await screen.findByRole("alert")).toHaveTextContent("This folder is not there any more.");
    expect(screen.getByRole("button", { name: "Change ~/gone" })).toBeEnabled();
  });
});
