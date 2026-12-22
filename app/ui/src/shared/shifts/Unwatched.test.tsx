import { HTTP_STATUS } from "@contracts/api";
import { SHIFT_ERROR_CODES } from "@contracts/shifts";
import { i18n } from "@core/i18n";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { Unwatched } from "./Unwatched";

/** A reason a later core sends, which the app has no words for. */
const NEW_REASON = { reason: "no watchman answered", words: { key: "fromALaterCore", values: {} } };

describe("a running shift nothing watches", () => {
  afterEach(async () => {
    await i18n.changeLanguage("en");
  });

  it("says why, tries again, and tells when it is watched", async () => {
    let tries = 0;
    stubFetch(({ url, method }) => {
      if (method !== "POST" || url !== "/api/projects/p1/shifts/night/watchman") return new Response(null, { status: HTTP_STATUS.notFound });
      tries += 1;
      return tries === 1 ? Response.json({ error: SHIFT_ERROR_CODES.actionFailed, detail: "the log is full" }, { status: HTTP_STATUS.conflict }) : Response.json({ outcome: "watched", shiftId: "night" });
    });
    const watched = vi.fn();
    renderWithProviders(<Unwatched projectId="p1" shiftId="night" why={NEW_REASON} onWatched={watched} />);
    expect(await screen.findByTestId("unwatched")).toHaveTextContent("no watchman answered");
    await userEvent.click(screen.getByRole("button", { name: "Turn the watchman on" }));
    expect(await screen.findByText(/the log is full/)).toBeInTheDocument();
    expect(watched).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Turn the watchman on" }));
    await vi.waitFor(() => { expect(watched).toHaveBeenCalledOnce(); });
  });

  it("says why in the reader's language, and why trying again did not help too", async () => {
    await i18n.changeLanguage("ru");
    const exited = { reason: "the watchman exited before it armed (status 3)", words: { key: "watchExited", values: { status: "3" } } };
    const off = { error: SHIFT_ERROR_CODES.actionFailed, detail: "watchMinutes is 0 in the project's rules", words: { key: "watchTurnedOff", values: {} } };
    stubFetch(() => Response.json(off, { status: HTTP_STATUS.conflict }));
    renderWithProviders(<Unwatched projectId="p1" shiftId="night" why={exited} />);
    const notice = await screen.findByTestId("unwatched");
    expect(notice).toHaveTextContent("Сторож завершился раньше, чем начал следить");
    expect(notice).not.toHaveTextContent("exited before it armed");
    await userEvent.click(screen.getByRole("button", { name: "Включить сторожа" }));
    expect(await screen.findByText(/Сторож выключен в настройках проекта/)).toBeInTheDocument();
    expect(notice).not.toHaveTextContent("watchMinutes");
  });
});
