import { SETTINGS_PATHS } from "@contracts/settings";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { AttachmentsSection } from "./AttachmentsSection";

describe("the largest attachment, in Settings", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("sets a limit in megabytes and clears it again", async () => {
    let maxBytes: number | null = null;
    const saves: StubRequest[] = [];
    stubFetch((request) => {
      if (request.url === SETTINGS_PATHS.settings && request.method === "PUT") {
        saves.push(request);
        maxBytes = (request.body as { attachments: { maxBytes: number | null } }).attachments.maxBytes;
      }
      return Response.json({ settings: { attachments: { maxBytes } }, hasOwnBackground: false });
    });
    renderWithProviders(<AttachmentsSection />);
    const box = await screen.findByRole("textbox", { name: "Largest attachment" });
    // No limit is set until the person sets one.
    expect(box).toHaveValue("");
    expect(screen.queryByRole("button", { name: "Remove the limit" })).toBeNull();

    await userEvent.type(box, "25{Enter}");
    await waitFor(() => { expect(saves).toHaveLength(1); });
    expect(saves[0]?.body).toEqual({ attachments: { maxBytes: 25_000_000 } });

    await userEvent.click(await screen.findByRole("button", { name: "Remove the limit" }));
    await waitFor(() => { expect(saves).toHaveLength(2); });
    expect(saves[1]?.body).toEqual({ attachments: { maxBytes: null } });
    await waitFor(() => { expect(box).toHaveValue(""); });
  });
});
