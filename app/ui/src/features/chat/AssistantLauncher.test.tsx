import { fireEvent, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { placeOf } from "./assistant-place";
import { AssistantLauncher } from "./AssistantLauncher";

const renderLauncher = () => {
  const onToggle = vi.fn();
  const onMove = vi.fn();
  renderWithProviders(
    <AssistantLauncher place={{ inline: "end", inlineOffset: 20, block: "bottom", blockOffset: 20 }} opened={false} hidden={false} onToggle={onToggle} onMove={onMove} />,
  );
  return { onToggle, onMove };
};

const grab = async () => {
  const button = await screen.findByRole("button", { name: "Open the assistant" });
  button.setPointerCapture = vi.fn();
  fireEvent.pointerDown(button, { clientX: window.innerWidth - 46, clientY: window.innerHeight - 46, pointerId: 1 });
  return button;
};

describe("the assistant's button", () => {
  it("opens the assistant on a click", async () => {
    const { onToggle, onMove } = renderLauncher();
    const button = await grab();
    fireEvent.pointerUp(button, { clientX: window.innerWidth - 46, clientY: window.innerHeight - 46, pointerId: 1 });
    fireEvent.click(button);
    expect(onToggle).toHaveBeenCalledTimes(1);
    expect(onMove).not.toHaveBeenCalled();
  });

  it("stays wherever it is dropped, measured from the nearer edges, without opening", async () => {
    const { onToggle, onMove } = renderLauncher();
    const button = await grab();
    fireEvent.pointerMove(button, { clientX: 300, clientY: 200, pointerId: 1 });
    fireEvent.pointerUp(button, { clientX: 300, clientY: 200, pointerId: 1 });
    fireEvent.click(button);
    expect(onMove).toHaveBeenCalledWith({ inline: "start", inlineOffset: 274, block: "top", blockOffset: 174 });
    expect(onToggle).not.toHaveBeenCalled();
  });

  it("still counts a quick flick as a drag when the release comes before any move is drawn", async () => {
    const { onToggle, onMove } = renderLauncher();
    const button = await grab();
    fireEvent.pointerUp(button, { clientX: 300, clientY: 200, pointerId: 1 });
    fireEvent.click(button);
    expect(onMove).toHaveBeenCalledWith({ inline: "start", inlineOffset: 274, block: "top", blockOffset: 174 });
    expect(onToggle).not.toHaveBeenCalled();
  });

  it("opens from the keyboard right after it was dragged", async () => {
    const { onToggle } = renderLauncher();
    const button = await grab();
    fireEvent.pointerUp(button, { clientX: 300, clientY: 200, pointerId: 1 });
    fireEvent.click(button);
    fireEvent.click(button);
    expect(onToggle).toHaveBeenCalledTimes(1);
  });

  it("stays where it was and closed when Escape drops the drag", async () => {
    const { onToggle, onMove } = renderLauncher();
    const button = await grab();
    fireEvent.pointerMove(button, { clientX: 300, clientY: 200, pointerId: 1 });
    fireEvent.keyDown(window, { key: "Escape" });
    fireEvent.pointerUp(button, { clientX: 300, clientY: 200, pointerId: 1 });
    fireEvent.click(button);
    expect(onMove).not.toHaveBeenCalled();
    expect(onToggle).not.toHaveBeenCalled();
  });

  it("measures from the reading direction's sides, and never closer to an edge than its room", () => {
    expect(placeOf(900, 700, 1000, 800, "ltr")).toEqual({ inline: "end", inlineOffset: 74, block: "bottom", blockOffset: 74 });
    expect(placeOf(900, 700, 1000, 800, "rtl")).toMatchObject({ inline: "start", inlineOffset: 74 });
    expect(placeOf(990, 10, 1000, 800, "ltr")).toMatchObject({ inlineOffset: 8, block: "top", blockOffset: 8 });
  });
});
