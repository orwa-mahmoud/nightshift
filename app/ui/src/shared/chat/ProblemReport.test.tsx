import { cleanup, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ActionCatalog } from "@shared/catalog/catalog";
import { ProblemReportActions } from "./ProblemReportActions";
import { ProblemReportDialog } from "./ProblemReportDialog";
import { hideReport } from "./problem-report";

const REPORT = {
  url: "https://github.com/orwa-mahmoud/nightshift/issues/new?template=bug_report.yml&harness=Cursor&version=1.0.0&host-version=Cursor&environment=macOS&what-happened=failed&repro=steps",
  fields: { title: "[bug]: The Health page stayed empty", harness: "Cursor", version: "1.0.0", "host-version": "Cursor 1, the app", environment: "macOS with zsh", "what-happened": "The Health page stayed empty.", repro: "Steps:\nOpen Health.\n\nError:\nThe findings did not load." },
  removed: ["project", "folder"],
};

describe("a problem report an agent writes", () => {
  afterEach(() => {
    hideReport();
    cleanup();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("shows every field and what was taken out, and opens nothing on GitHub", async () => {
    stubFetch(({ url, method }) => {
      if (method === "POST" && url.endsWith("/problem-reports")) return Response.json(REPORT);
      return new Response(null, { status: 404 });
    });
    const open = vi.spyOn(window, "open").mockImplementation(() => null);
    const catalog = new ActionCatalog();
    renderWithProviders(
      <>
        <ProblemReportActions />
        <ProblemReportDialog />
      </>,
      { catalog },
    );
    await vi.waitFor(() => {
      expect(catalog.describe("problem.report")).toBeDefined();
    });
    const receipt = await catalog.execute({
      key: "problem.report",
      args: { projectId: "p1", happened: "The Health page stayed empty.", steps: "Open Health.", error: "The findings did not load." },
      idempotencyKey: "report-1",
    });
    expect(receipt.status).toBe("executed");
    // The agent never holds the form's address: only the person's click opens it.
    expect(JSON.stringify(receipt)).not.toContain(REPORT.url);
    const dialog = await screen.findByTestId("problem-report-dialog");
    expect(dialog).toHaveTextContent("The Health page stayed empty.");
    expect(dialog).toHaveTextContent("Open Health.");
    expect(dialog).toHaveTextContent("The findings did not load.");
    expect(dialog).toHaveTextContent("Taken out: project names and folder paths.");
    const link = screen.getByRole("link", { name: "Open the form on GitHub" });
    expect(link).toHaveAttribute("href", REPORT.url);
    expect(link).toHaveAttribute("target", "_blank");
    expect(open).not.toHaveBeenCalled();
  });
});
