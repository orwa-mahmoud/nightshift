import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TourSection } from "@features/settings/TourSection";
import { Dialog } from "@shared/ui/Dialog";
import { renderWithProviders } from "../../../test/render";
import { stubFetch } from "../../../test/fetch-stub";
import { Tour } from "./Tour";

/** What the core keeps: the tour's setting, changed by every save. */
let kept: { tourSeen?: boolean };
let saves: unknown[];

describe("the tour of the app", () => {
  beforeEach(() => {
    kept = { tourSeen: false };
    saves = [];
    stubFetch(({ url, method, body }) => {
      if (url === "/api/settings" && method === "PUT") {
        saves.push(body);
        kept = { ...kept, ...(body as { tourSeen?: boolean }) };
      }
      return Response.json({ settings: kept, hasOwnBackground: false });
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("the tour shows once: closing it at any stop records it, and Settings opens it again", async () => {
    const first = renderWithProviders(
      <>
        <Tour />
        <TourSection />
      </>,
    );
    expect(await screen.findByTestId("tour")).toHaveAttribute("data-stop", "projects");
    await userEvent.click(screen.getByRole("button", { name: "Next" }));
    expect(screen.getByTestId("tour")).toHaveAttribute("data-stop", "project");
    await userEvent.click(screen.getByRole("button", { name: "Skip the tour" }));
    await waitFor(() => { expect(screen.queryByRole("dialog")).not.toBeInTheDocument(); });
    expect(saves).toEqual([{ tourSeen: true }]);
    first.unmount();

    // The next visit reads the kept setting and shows no tour.
    renderWithProviders(
      <>
        <Tour />
        <TourSection />
      </>,
    );
    const again = await screen.findByRole("button", { name: "Take the tour" });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    // Settings opens it again, from its first stop, and walking to the end closes it for good.
    await userEvent.click(again);
    expect(await screen.findByTestId("tour")).toHaveAttribute("data-stop", "projects");
    for (let step = 0; step < 4; step += 1) await userEvent.click(screen.getByRole("button", { name: "Next" }));
    await userEvent.click(screen.getByRole("button", { name: "Done" }));
    await waitFor(() => { expect(screen.queryByRole("dialog")).not.toBeInTheDocument(); });
    expect(saves).toEqual([{ tourSeen: true }, { tourSeen: false }, { tourSeen: true }]);
  });

  it("waits while another window is open, and shows once that is closed", async () => {
    const Page = () => {
      const [open, setOpen] = useState(true);
      return (
        <>
          <Tour />
          <Dialog opened={open} onClose={() => { setOpen(false); }} title="An item">Its plan</Dialog>
        </>
      );
    };
    renderWithProviders(<Page />);
    await waitFor(() => { expect(screen.getByRole("dialog", { name: "An item" })).toBeVisible(); });
    await waitFor(() => { expect(screen.queryByTestId("tour")).not.toBeInTheDocument(); });
    await userEvent.keyboard("{Escape}");
    expect(await screen.findByTestId("tour")).toBeVisible();
  });

  it("keeps the focus in the tour when Back returns to the first stop, where Back is gone", async () => {
    renderWithProviders(<Tour />);
    await screen.findByTestId("tour");
    await userEvent.click(screen.getByRole("button", { name: "Next" }));
    screen.getByRole("button", { name: "Back" }).focus();
    await userEvent.keyboard("{Enter}");
    expect(screen.getByTestId("tour")).toHaveAttribute("data-stop", "projects");
    expect(screen.getByRole("button", { name: "Next" })).toHaveFocus();
  });

  it("closes at the first press when that cannot be saved, and still opens again from Settings", async () => {
    stubFetch(({ method, body }) => {
      const isClosing = method === "PUT" && (body as { tourSeen?: boolean }).tourSeen === true;
      return isClosing ? Response.json({ error: ERROR_CODES.internal }, { status: HTTP_STATUS.internalError }) : Response.json({ settings: kept, hasOwnBackground: false });
    });
    renderWithProviders(
      <>
        <Tour />
        <TourSection />
      </>,
    );
    await screen.findByTestId("tour");
    await userEvent.click(screen.getByRole("button", { name: "Skip the tour" }));
    await waitFor(() => { expect(screen.queryByRole("dialog")).not.toBeInTheDocument(); });
    await userEvent.click(screen.getByRole("button", { name: "Take the tour" }));
    expect(await screen.findByTestId("tour")).toBeInTheDocument();
  });

  it("shows no tour when the core does not send the setting", async () => {
    kept = {};
    renderWithProviders(
      <>
        <Tour />
        <TourSection />
      </>,
    );
    await screen.findByRole("button", { name: "Take the tour" });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});
