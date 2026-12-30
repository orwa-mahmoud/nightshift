import type { UpdatesReport } from "@contracts/updates";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { UP_TO_DATE } from "../../../test/updates";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { UpdatesSection } from "@features/settings/UpdatesSection";
import { UpdateList } from "@shared/updates/UpdateList";
import { UpdateActions } from "@shared/updates/UpdateActions";
import { UpdatePill } from "./UpdatePill";

const CLAUDE = { host: "claude", connection: null, title: "Claude Code", version: "0.55.0", updatable: true };
const CURSOR = { host: "cursor", connection: null, title: "Cursor", version: "0.54.0", updatable: false };
const BEHIND: UpdatesReport = { ...UP_TO_DATE, screens: { version: "1.0.0", ready: "1.1.0" }, plugin: { newest: "0.57.0", old: [CLAUDE, CURSOR] } };

let report: UpdatesReport;
let looks: boolean;
let refusal: Response | null;
let sent: { method: string; url: string; body: unknown }[];

describe("newer versions", () => {
  beforeEach(() => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    report = BEHIND;
    looks = true;
    refusal = null;
    sent = [];
    stubFetch(({ url, method, body }) => {
      if (method !== "GET") sent.push({ method, url, body });
      if (url === "/api/settings") {
        if (method === "PUT") looks = (body as { updateChecks: boolean }).updateChecks;
        return Response.json({ settings: { updateChecks: looks }, hasOwnBackground: false });
      }
      if (method === "POST" && refusal !== null) return refusal;
      if (url === "/api/agents/claude/plugin") {
        report = { ...report, plugin: { ...report.plugin, old: [CURSOR] } };
        return Response.json({ host: "claude", plugin: { version: "0.57.0" } });
      }
      if (url === "/api/updates/screens") report = { ...report, screens: { version: "1.1.0", ready: null } };
      return Response.json(report);
    });
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  const open = async () => {
    renderWithProviders(<><UpdateActions /><UpdatePill /></>);
    await userEvent.click(await screen.findByRole("button", { name: "Update" }));
    return screen.findByTestId("updates");
  };

  it("updates one agent's copy and leaves the one only its own settings can update", async () => {
    const list = await open();
    expect(within(list).getByTestId("fix-steps")).toHaveTextContent("agent plugin marketplace update");
    await userEvent.click(within(list).getByRole("button", { name: "Update" }));
    expect(await within(list).findByRole("status")).toHaveTextContent("Claude Code");
    expect(sent.map((one) => one.url)).toEqual(["/api/agents/claude/plugin"]);
    expect(within(list).queryByRole("button", { name: "Update" })).toBeNull();
  });

  it("shows the new screens only once they are installed", async () => {
    const onUpdated = vi.fn();
    renderWithProviders(<><UpdateActions /><UpdateList report={BEHIND} onUpdated={onUpdated} /></>);
    const button = await screen.findByRole("button", { name: "Update and reload" });
    refusal = Response.json({ error: "update-failed", detail: "the archive does not match" }, { status: 500 });
    await userEvent.click(button);
    expect(await screen.findByText(/you keep the ones you have/)).toBeInTheDocument();
    expect(onUpdated).not.toHaveBeenCalled();
    refusal = null;
    await userEvent.click(button);
    await waitFor(() => { expect(onUpdated).toHaveBeenCalledOnce(); });
  });

  it("shows nothing while everything is current, or the person turned the look off", async () => {
    report = UP_TO_DATE;
    const { unmount } = renderWithProviders(<><UpdateActions /><UpdatePill /><UpdatesSection /></>);
    expect(await screen.findByText("Everything is up to date.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Update" })).toBeNull();
    unmount();
    report = BEHIND;
    looks = false;
    renderWithProviders(<><UpdateActions /><UpdatePill /><UpdatesSection /></>);
    await waitFor(() => { expect(screen.getByRole("switch", { name: "Check automatically" })).not.toBeChecked(); });
    await screen.findByRole("button", { name: "Update and reload" });
    expect(screen.queryByTestId("updates")).toBeNull();
    // The one in Settings is there to press; the one in the strip is not.
    expect(screen.getAllByRole("button", { name: "Update" })).toHaveLength(1);
  });

  it("looks now when asked, and keeps the choice to look by itself", async () => {
    report = { ...UP_TO_DATE, failed: true };
    renderWithProviders(<><UpdateActions /><UpdatesSection /></>);
    expect(await screen.findByText(/did not get through/)).toBeInTheDocument();
    report = UP_TO_DATE;
    await userEvent.click(screen.getByRole("button", { name: "Check now" }));
    expect(await screen.findByText("Everything is up to date.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("switch", { name: "Check automatically" }));
    await waitFor(() => { expect(sent.at(-1)).toEqual({ method: "PUT", url: "/api/settings", body: { updateChecks: false } }); });
  });
});
