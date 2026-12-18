import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useMemo, useState } from "react";
import { MemoryRouter } from "react-router";
import { describe, expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { PageAction, PageBarProvider, PageHeading, PageMenu, PageMenuProvider, usePageMenuRegistry } from "./PageActions";

/** A page with a name, one plain action and two grouped ones. */
const Page = ({ calls }: Readonly<{ calls: string[] }>) => (
  <main data-testid="page">
    <PageHeading name="Tidy the logs" trail={[{ label: "Projects", to: "/" }]} status={<span>Running</span>} />
    <PageAction label="Open the floor" onClick={() => calls.push("floor")} />
    <PageAction group="Start a session" label="Plan" onClick={() => calls.push("plan")} />
    <PageAction group="Start a session" label="Review" onClick={() => calls.push("review")} />
  </main>
);

/** A frame stand-in: the bar's name place, its menu of actions, and a page that can leave. */
const Framed = ({ calls }: Readonly<{ calls: string[] }>) => {
  const [title, setTitle] = useState<HTMLElement | null>(null);
  const [shown, setShown] = useState(true);
  const menu = usePageMenuRegistry();
  const bar = useMemo(() => ({ title, tools: null, sections: null, search: null, primary: null }), [title]);
  return (
    <MemoryRouter>
      <div data-testid="bar-title" ref={setTitle} />
      {menu.count > 0 && <PageMenu entries={menu.entries} />}
      <button type="button" onClick={() => { setShown(false); }}>
        Leave the page
      </button>
      <PageMenuProvider value={menu.registry}>
        <PageBarProvider value={bar}>{shown && <Page calls={calls} />}</PageBarProvider>
      </PageMenuProvider>
    </MemoryRouter>
  );
};

describe("the page bar", () => {
  it("holds the page's name and path, puts its actions in one grouped menu, and drops them when the page leaves", async () => {
    const calls: string[] = [];
    renderWithProviders(<Framed calls={calls} />);
    const title = screen.getByTestId("bar-title");
    expect(title).toContainElement(await screen.findByRole("heading", { name: "Tidy the logs" }));
    expect(title).toContainElement(screen.getByRole("link", { name: "Projects" }));
    expect(title).toHaveTextContent("Running");
    expect(screen.getByTestId("page")).toBeEmptyDOMElement();

    await userEvent.click(await screen.findByRole("button", { name: "More actions" }));
    expect(await screen.findByText("Start a session")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("menuitem", { name: "Review" }));
    expect(calls).toEqual(["review"]);

    await userEvent.click(screen.getByRole("button", { name: "More actions" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Open the floor" }));
    expect(calls).toEqual(["review", "floor"]);

    await userEvent.click(screen.getByRole("button", { name: "Leave the page" }));
    expect(screen.queryByRole("button", { name: "More actions" })).not.toBeInTheDocument();
  });
});
