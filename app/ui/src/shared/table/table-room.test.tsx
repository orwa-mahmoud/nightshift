import { act, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { useTableRoom } from "./use-table-room";

/** The least the table can be drawn in, in pixels. */
const LEAST = 900;
let room = 0;
let resized: () => void = () => undefined;

const List = () => {
  const { watch, tooNarrow } = useTableRoom();
  return <div ref={watch}>{tooNarrow ? <p>cards</p> : <div><table><tbody><tr><td>row</td></tr></tbody></table></div>}</div>;
};

const resizeTo = (width: number) => { act(() => { room = width; resized(); }); };

afterEach(() => { vi.restoreAllMocks(); vi.unstubAllGlobals(); });

it("gives way to the cards while the table does not fit, and comes back once it does", () => {
  vi.stubGlobal("ResizeObserver", class {
    constructor(told: () => void) { resized = told; }
    readonly observe = (): void => undefined;
    readonly unobserve = (): void => undefined;
    readonly disconnect = (): void => undefined;
  });
  vi.spyOn(Element.prototype, "clientWidth", "get").mockImplementation(() => room);
  vi.spyOn(Element.prototype, "scrollWidth", "get").mockImplementation(() => Math.max(room, LEAST));
  room = 1200;
  renderWithProviders(<List />);
  expect(screen.getByRole("table")).toBeInTheDocument();
  resizeTo(850);
  expect(screen.queryByRole("table")).toBeNull();
  resizeTo(880);
  expect(screen.queryByRole("table")).toBeNull();
  resizeTo(LEAST);
  expect(screen.getByRole("table")).toBeInTheDocument();
});
