import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ChatSection } from "./ChatSection";
import { ContextSection } from "./ContextSection";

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
    const handoff = screen.getByRole("textbox", { name: "How much a joining agent reads" });
    await userEvent.clear(handoff);
    await userEvent.type(handoff, "250000{Enter}");
    await waitFor(() => { expect(saves.at(-1)?.body).toEqual({ chat: { handoffChars: 250000 } }); });
  });

  it("says a limit was not saved, keeps what was typed, and sends it again", async () => {
    const saves: StubRequest[] = [];
    stubFetch((request) => {
      if (request.method !== "PUT") return Response.json({ settings: { chat: { idleStopMinutes: 10, handoffChars: 60000 } }, hasOwnBackground: false });
      saves.push(request);
      return Response.json({ error: "internal" }, { status: 500 });
    });
    renderWithProviders(<ChatSection />);
    const idle = await screen.findByRole("textbox", { name: "Stop an idle agent after" });
    await userEvent.clear(idle);
    await userEvent.type(idle, "25{Enter}");
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    expect(idle).toHaveValue("25 min");
    await userEvent.type(idle, "{Enter}");
    await waitFor(() => { expect(saves).toHaveLength(2); });
  });

  it("takes a share typed digit by digit, and marks one outside its range instead of saving it", async () => {
    const saves: StubRequest[] = [];
    let contextThresholds = { amber: 60, red: 80 };
    stubFetch((request) => {
      if (request.method === "PUT") {
        saves.push(request);
        contextThresholds = { ...contextThresholds, ...(request.body as { contextThresholds: Partial<typeof contextThresholds> }).contextThresholds };
      }
      return Response.json({ settings: { contextThresholds }, hasOwnBackground: false });
    });
    renderWithProviders(<ContextSection />);
    const red = await screen.findByRole("textbox", { name: "The ring turns red at" });
    await userEvent.clear(red);
    await userEvent.type(red, "75{Enter}");
    await waitFor(() => { expect(saves.map((save) => save.body)).toEqual([{ contextThresholds: { red: 75 } }]); });
    await userEvent.clear(red);
    await userEvent.type(red, "40{Enter}");
    expect(red).toBeInvalid();
    expect(red).toHaveValue("40%");
    expect(saves).toHaveLength(1);
  });
});
