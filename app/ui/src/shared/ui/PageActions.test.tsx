import { Button } from "@mantine/core";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useMemo, useState } from "react";
import { MemoryRouter } from "react-router";
import { describe, expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { PageAction, PageActions, PageBarProvider, PageHeading } from "./PageActions";

/** A frame stand-in: a bar with a place for the page's name and one for its actions, and a page that fills them. */
const Framed = ({ onStop, onFloor }: Readonly<{ onStop: () => void; onFloor: () => void }>) => {
  const [title, setTitle] = useState<HTMLElement | null>(null);
  const [actions, setActions] = useState<HTMLElement | null>(null);
  const bar = useMemo(() => ({ title, tools: null, sections: null, actions }), [title, actions]);
  return (
    <MemoryRouter>
      <div data-testid="bar-title" ref={setTitle} />
      <div data-testid="bar-actions" ref={setActions} />
      <PageBarProvider value={bar}>
        <main data-testid="page">
          <PageHeading name="Tidy the logs" trail={[{ label: "Projects", to: "/" }]} status={<span>Running</span>} />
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
      </PageBarProvider>
    </MemoryRouter>
  );
};

describe("the page bar", () => {
  it("holds the page's name and path at its start and its actions at its end, and the actions work", async () => {
    const calls: string[] = [];
    renderWithProviders(<Framed onStop={() => calls.push("stop")} onFloor={() => calls.push("floor")} />);
    const title = screen.getByTestId("bar-title");
    expect(title).toContainElement(await screen.findByRole("heading", { name: "Tidy the logs" }));
    expect(title).toContainElement(screen.getByRole("link", { name: "Projects" }));
    expect(title).toHaveTextContent("Running");
    const actions = screen.getByTestId("bar-actions");
    expect(actions).toContainElement(screen.getByRole("button", { name: "Open the floor" }));
    expect(actions).toContainElement(screen.getByRole("button", { name: "More" }));
    expect(screen.getByTestId("page")).toBeEmptyDOMElement();

    await userEvent.click(screen.getByRole("button", { name: "Open the floor" }));
    expect(calls).toEqual(["floor"]);

    expect(screen.queryByRole("button", { name: "Stop the shift" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "More" }));
    await userEvent.click(await screen.findByRole("button", { name: "Stop the shift" }));
    expect(calls).toEqual(["floor", "stop"]);
    expect(screen.queryByRole("button", { name: "Stop the shift" })).not.toBeInTheDocument();
  });
});
