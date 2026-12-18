import { SETTINGS_PATHS } from "@contracts/settings";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { CharactersSection } from "./CharactersSection";

describe("plain view, in Settings", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("turns plain view on and off", async () => {
    let plain = false;
    const saves: StubRequest[] = [];
    stubFetch((request) => {
      if (request.url === SETTINGS_PATHS.settings && request.method === "PUT") {
        saves.push(request);
        plain = (request.body as { characters: { plain: boolean } }).characters.plain;
      }
      return Response.json({ settings: { characters: { plain } }, hasOwnBackground: false });
    });
    renderWithProviders(<CharactersSection />);
    const toggle = await screen.findByRole("switch", { name: "Plain view" });
    expect(toggle).not.toBeChecked();
    await userEvent.click(toggle);
    await waitFor(() => { expect(saves).toHaveLength(1); });
    expect(saves[0]?.body).toEqual({ characters: { plain: true } });
    await waitFor(() => { expect(toggle).toBeChecked(); });
    await userEvent.click(toggle);
    await waitFor(() => { expect(saves[1]?.body).toEqual({ characters: { plain: false } }); });
  });
});
