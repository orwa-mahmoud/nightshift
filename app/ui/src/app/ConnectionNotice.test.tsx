import { API_PATHS, ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import { getJson } from "@shared/api/client";
import { QueryState } from "@shared/ui/QueryState";
import { useQuery } from "@tanstack/react-query";
import { screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { START_PATHS } from "@contracts/start";
import { stubFetch } from "../../test/fetch-stub";
import { renderWithProviders } from "../../test/render";
import { ConnectionNotice } from "./ConnectionNotice";
import { LiveUpdates } from "./LiveUpdates";

/** How the app behind the page stands: answering with this word, stopped, or started again. */
let app: { readonly says: string } | "stopped" | "restarted";

/** What the page put on the clipboard. */
let copied: string[];

const Reader = () => {
  const read = useQuery({ queryKey: ["words"], queryFn: () => getJson<{ words: string }>(API_PATHS.projects) });
  return (
    <>
      <button type="button" onClick={() => void read.refetch()}>
        Look again
      </button>
      <QueryState isPending={read.isPending} error={read.error} hasData={read.data !== undefined} onRetry={() => undefined}>
        <p>{read.data?.words}</p>
      </QueryState>
    </>
  );
};

describe("the app behind the page stops and comes back", () => {
  beforeEach(() => {
    app = { says: "before" };
    copied = [];
    vi.stubGlobal("navigator", Object.assign(Object.create(navigator) as Navigator, { clipboard: { writeText: (text: string) => { copied.push(text); return Promise.resolve(); } } }));
    stubFetch((request) => {
      if (app === "stopped") throw new TypeError("Failed to fetch");
      if (request.url === START_PATHS.command) return Response.json({ command: "npx nightshift-agents" });
      if (app === "restarted") return Response.json({ error: ERROR_CODES.unauthorized }, { status: HTTP_STATUS.unauthorized });
      return Response.json({ words: app.says });
    });
  });
  afterEach(() => { vi.unstubAllGlobals(); });

  it("gives a browser that never signed in the command that signs it in, to copy", async () => {
    app = "restarted";
    renderWithProviders(
      <>
        <LiveUpdates />
        <Reader />
        <ConnectionNotice />
      </>,
    );
    await screen.findByText("This browser is not signed in");
    expect(await screen.findByText("npx nightshift-agents")).toBeVisible();
    screen.getByRole("button", { name: "Copy" }).click();
    await waitFor(() => { expect(copied).toEqual(["npx nightshift-agents"]); });

    app = { says: "signed in" };
    await waitFor(() => { expect(screen.queryByRole("alert")).toBeNull(); }, { timeout: 5000 });
  });

  it("does not say the app stopped when calls are lost for a moment and it answers again", async () => {
    renderWithProviders(
      <>
        <LiveUpdates />
        <ConnectionNotice />
        <Reader />
      </>,
    );
    await screen.findByText("before");
    let asked = 0;
    stubFetch(() => {
      asked += 1;
      if (asked <= 2) throw new TypeError("Failed to fetch");
      return Response.json({ words: "before" });
    });
    screen.getByRole("button", { name: "Look again" }).click();
    await waitFor(() => { expect(asked).toBeGreaterThan(2); }, { timeout: 5000 });
    expect(screen.queryByTestId("connection-notice")).toBeNull();
  });

  it("says so once, keeps what the page showed, and reads everything again by itself", async () => {
    renderWithProviders(
      <>
        <LiveUpdates />
        <Reader />
        <ConnectionNotice />
      </>,
    );
    await screen.findByText("before");
    expect(screen.queryByRole("alert")).toBeNull();

    app = "stopped";
    screen.getByRole("button", { name: "Look again" }).click();
    await screen.findByText("Nightshift isn't running", undefined, { timeout: 5000 });
    expect(screen.getByText("npx nightshift-agents")).toBeVisible();
    screen.getByRole("button", { name: "Copy" }).click();
    await screen.findByRole("button", { name: "Copied" });
    expect(copied).toEqual(["npx nightshift-agents"]);
    expect(screen.getAllByRole("alert")).toHaveLength(1);
    expect(screen.getByText("before")).toBeVisible();

    app = "restarted";
    await screen.findByText("This browser is not signed in", undefined, { timeout: 5000 });
    expect(screen.getByText("before")).toBeVisible();

    app = { says: "after" };
    await screen.findByText("after", undefined, { timeout: 5000 });
    await waitFor(() => { expect(screen.queryByRole("alert")).toBeNull(); });
  });
});
