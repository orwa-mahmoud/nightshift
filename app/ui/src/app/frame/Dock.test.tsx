import type { DockSide, DockVisibility } from "@contracts/settings";
import { fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { NAV_ENTRIES } from "../nav";
import { Dock, nearestSide } from "./Dock";

const renderDock = (side: DockSide, visibility: DockVisibility, dir: "ltr" | "rtl" = "ltr", path = "/") => {
  const onChange = vi.fn();
  const router = createMemoryRouter([
    { path: "*", element: <Dock entries={NAV_ENTRIES} side={side} visibility={visibility} onChange={onChange} /> },
  ], { initialEntries: [path] });
  renderWithProviders(<RouterProvider router={router} />, { dir });
  return { onChange };
};

describe("nearestSide", () => {
  it("picks the closest edge, with left and right swapped in right to left", () => {
    expect(nearestSide(5, 300, 1000, 600, "ltr")).toBe("left");
    expect(nearestSide(5, 300, 1000, 600, "rtl")).toBe("right");
    expect(nearestSide(500, 590, 1000, 600, "ltr")).toBe("bottom");
    expect(nearestSide(500, 4, 1000, 600, "ltr")).toBe("top");
  });
});

describe("the dock", () => {
  it("shows Projects as the current section while viewing a shift", async () => {
    renderDock("bottom", "shown", "ltr", "/projects/p1/shifts/tidy-logs");
    const projects = await screen.findByRole("link", { name: "Projects" });
    expect(projects).toHaveAttribute("aria-current", "location");
    expect(projects).toHaveAttribute("data-active", "true");
    await userEvent.click(projects);
    expect(projects).toHaveAttribute("aria-current", "page");
  });

  it("shows Settings as the section of a page Settings leads to", async () => {
    renderDock("bottom", "shown", "ltr", "/characters");
    expect(await screen.findByRole("link", { name: "Settings" })).toHaveAttribute("aria-current", "location");
  });

  it("collapses in one click", async () => {
    const { onChange } = renderDock("bottom", "shown");
    await userEvent.click(await screen.findByRole("button", { name: "Collapse" }));
    expect(onChange).toHaveBeenCalledWith({ visibility: "collapsed" });
  });

  it("moves focus along its entries with the arrow keys", async () => {
    renderDock("bottom", "shown");
    const projects = await screen.findByRole("link", { name: "Projects" });
    projects.focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByRole("link", { name: "Conversations" })).toHaveFocus();
    await userEvent.keyboard("{End}");
    expect(screen.getByRole("button", { name: "Collapse" })).toHaveFocus();
    await userEvent.keyboard("{Home}");
    expect(projects).toHaveFocus();
  });

  it("goes the other way in right to left", async () => {
    renderDock("bottom", "shown", "rtl");
    const projects = await screen.findByRole("link", { name: "Projects" });
    projects.focus();
    await userEvent.keyboard("{ArrowLeft}");
    expect(screen.getByRole("link", { name: "Conversations" })).toHaveFocus();
  });

  it("shows only an open button while collapsed", async () => {
    const { onChange } = renderDock("left", "collapsed");
    expect(screen.queryByRole("link", { name: "Projects" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Open the dock" }));
    expect(onChange).toHaveBeenCalledWith({ visibility: "shown" });
  });

  it("stays hidden until the pointer reaches its edge or the keyboard enters it", async () => {
    renderDock("bottom", "auto-hide");
    const nav = await screen.findByRole("navigation", { name: "Main" });
    expect(nav).toHaveAttribute("data-hidden", "true");
    fireEvent.pointerMove(window, { clientX: 400, clientY: window.innerHeight - 2 });
    await waitFor(() => { expect(nav).toHaveAttribute("data-hidden", "false"); });
    fireEvent.pointerMove(window, { clientX: 400, clientY: 100 });
    await waitFor(() => { expect(nav).toHaveAttribute("data-hidden", "true"); });
    screen.getByRole("link", { name: "Projects" }).focus();
    await waitFor(() => { expect(nav).toHaveAttribute("data-hidden", "false"); });
  });

  describe("dragged by its grip", () => {
    const grab = async () => {
      const grip = await screen.findByRole("button", { name: "Drag to move the dock" });
      // jsdom has no pointer capture; the grip takes the pointer in a browser.
      grip.setPointerCapture = vi.fn();
      fireEvent.pointerDown(grip, { clientX: 500, clientY: window.innerHeight - 20, pointerId: 1 });
      fireEvent.pointerMove(grip, { clientX: 15, clientY: 300, pointerId: 1 });
      return grip;
    };

    it("follows the pointer, outlines the side it will land on, and lands there", async () => {
      const { onChange } = renderDock("bottom", "shown");
      const grip = await grab();
      const nav = screen.getByRole("navigation", { name: "Main" });
      expect(nav.style.left).not.toBe("");
      expect(nav.style.top).not.toBe("");
      expect(screen.getByTestId("dock-landing")).toHaveAttribute("data-side", "left");
      fireEvent.pointerUp(grip, { clientX: 15, clientY: 300, pointerId: 1 });
      expect(onChange).toHaveBeenCalledWith({ side: "left" });
      expect(screen.queryByTestId("dock-landing")).not.toBeInTheDocument();
    });

    it("stays where it is when the grip is only clicked", async () => {
      const { onChange } = renderDock("bottom", "shown");
      const grip = await screen.findByRole("button", { name: "Drag to move the dock" });
      grip.setPointerCapture = vi.fn();
      fireEvent.pointerDown(grip, { clientX: 500, clientY: window.innerHeight - 20, pointerId: 1 });
      fireEvent.pointerMove(grip, { clientX: 501, clientY: window.innerHeight - 19, pointerId: 1 });
      fireEvent.pointerUp(grip, { clientX: 501, clientY: window.innerHeight - 19, pointerId: 1 });
      expect(screen.getByRole("navigation", { name: "Main" }).style.left).toBe("");
      expect(screen.queryByTestId("dock-landing")).not.toBeInTheDocument();
      expect(onChange).not.toHaveBeenCalled();
    });

    it("lands on the side of a quick flick whose release comes before any move is drawn", async () => {
      const { onChange } = renderDock("bottom", "shown");
      const grip = await screen.findByRole("button", { name: "Drag to move the dock" });
      grip.setPointerCapture = vi.fn();
      fireEvent.pointerDown(grip, { clientX: 500, clientY: window.innerHeight - 20, pointerId: 1 });
      fireEvent.pointerUp(grip, { clientX: 15, clientY: 300, pointerId: 1 });
      expect(onChange).toHaveBeenCalledWith({ side: "left" });
    });

    it("drops back where it started on Escape", async () => {
      const { onChange } = renderDock("bottom", "shown");
      const grip = await grab();
      fireEvent.keyDown(window, { key: "Escape" });
      expect(screen.queryByTestId("dock-landing")).not.toBeInTheDocument();
      expect(screen.getByRole("navigation", { name: "Main" }).style.left).toBe("");
      fireEvent.pointerUp(grip, { clientX: 15, clientY: 300, pointerId: 1 });
      expect(onChange).not.toHaveBeenCalled();
    });
  });

  describe("collapsed", () => {
    it("stays collapsed when a drag dropped with Escape is let go", async () => {
      const { onChange } = renderDock("bottom", "collapsed");
      const button = await screen.findByRole("button", { name: "Open the dock" });
      button.setPointerCapture = vi.fn();
      fireEvent.pointerDown(button, { clientX: 500, clientY: window.innerHeight - 20, pointerId: 1 });
      fireEvent.pointerMove(button, { clientX: 15, clientY: 300, pointerId: 1 });
      fireEvent.keyDown(window, { key: "Escape" });
      fireEvent.pointerUp(button, { clientX: 15, clientY: 300, pointerId: 1 });
      fireEvent.click(button);
      expect(onChange).not.toHaveBeenCalled();
    });

    it("opens on a click, and moves to another side when dragged without opening", async () => {
      const { onChange } = renderDock("bottom", "collapsed");
      const button = await screen.findByRole("button", { name: "Open the dock" });
      button.setPointerCapture = vi.fn();
      fireEvent.pointerDown(button, { clientX: 500, clientY: window.innerHeight - 20, pointerId: 1 });
      fireEvent.pointerUp(button, { clientX: 500, clientY: window.innerHeight - 20, pointerId: 1 });
      fireEvent.click(button);
      expect(onChange).toHaveBeenCalledWith({ visibility: "shown" });

      onChange.mockClear();
      fireEvent.pointerDown(button, { clientX: 500, clientY: window.innerHeight - 20, pointerId: 1 });
      fireEvent.pointerMove(button, { clientX: 15, clientY: 300, pointerId: 1 });
      expect(screen.getByTestId("dock-landing")).toHaveAttribute("data-side", "left");
      fireEvent.pointerUp(button, { clientX: 15, clientY: 300, pointerId: 1 });
      fireEvent.click(button);
      expect(onChange).toHaveBeenCalledWith({ side: "left" });
      expect(onChange).not.toHaveBeenCalledWith({ visibility: "shown" });
    });
  });
});
