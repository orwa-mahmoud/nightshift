import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ChatSection } from "./ChatSection";

describe("the conversations settings", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("saves each limit the person types, and 0 for no limit", async () => {
    const saves: StubRequest[] = [];
    let chat = { idleStopMinutes: 10, handoffChars: 60000 };
    stubFetch((request) => {
      if (request.method === "PUT") {
        saves.push(request);
        chat = { ...chat, ...(request.body as { chat: Partial<typeof chat> }).chat };
      }
      return Response.json({ settings: { chat }, hasOwnBackground: false });
    });
    renderWithProviders(<ChatSection />);
    const idle = await screen.findByRole("textbox", { name: "Stop an idle agent after" });
    await waitFor(() => { expect(idle).toHaveValue("10 min"); });
    await userEvent.clear(idle);
    await userEvent.type(idle, "0{Enter}");
    await waitFor(() => { expect(saves.map((save) => save.body)).toEqual([{ chat: { idleStopMinutes: 0 } }]); });
    const handoff = screen.getByRole("textbox", { name: "Earlier conversation handed to a new agent" });
    await userEvent.clear(handoff);
    await userEvent.type(handoff, "250000{Enter}");
    await waitFor(() => { expect(saves.at(-1)?.body).toEqual({ chat: { handoffChars: 250000 } }); });
  });
});
