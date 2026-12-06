import { Button } from "@mantine/core";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { PageAction, PageActions, PageActionsSlotProvider, PageTitle } from "./PageActions";

/** A frame stand-in: a corner for the actions, and a page that fills it. */
const Framed = ({ onStop, onFloor }: Readonly<{ onStop: () => void; onFloor: () => void }>) => {
  const [slot, setSlot] = useState<HTMLElement | null>(null);
  return (
    <>
      <div data-testid="corner" ref={setSlot} />
      <PageActionsSlotProvider value={slot}>
        <main data-testid="page">
          <PageTitle name="Tidy the logs" status={<span>Running</span>} />
          <PageAction label="Open the floor" onClick={onFloor} />
          <PageActions label="More">
            {(close) => (
              <Button
                onClick={() => {
                  close();
                  onStop();
                }}
              >
                Stop the shift
              </Button>
            )}
          </PageActions>
        </main>
      </PageActionsSlotProvider>
    </>
  );
};

describe("a page's floating actions", () => {
  it("float in the frame's corner by name, while the page's name and state stay on the page", async () => {
    const calls: string[] = [];
    renderWithProviders(<Framed onStop={() => calls.push("stop")} onFloor={() => calls.push("floor")} />);
    const corner = screen.getByTestId("corner");
    expect(corner).toContainElement(await screen.findByRole("button", { name: "Open the floor" }));
    expect(corner).toContainElement(screen.getByRole("button", { name: "More" }));
    expect(screen.getByTestId("page")).toHaveTextContent("Tidy the logs");
    expect(screen.getByTestId("page")).toHaveTextContent("Running");

    await userEvent.click(screen.getByRole("button", { name: "Open the floor" }));
    expect(calls).toEqual(["floor"]);

    expect(screen.queryByRole("button", { name: "Stop the shift" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "More" }));
    await userEvent.click(await screen.findByRole("button", { name: "Stop the shift" }));
    expect(calls).toEqual(["floor", "stop"]);
    expect(screen.queryByRole("button", { name: "Stop the shift" })).not.toBeInTheDocument();
  });
});
