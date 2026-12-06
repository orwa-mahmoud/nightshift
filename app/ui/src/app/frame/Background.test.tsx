import { MantineProvider } from "@mantine/core";
import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { Background } from "./Background";

const renderIn = (scheme: "light" | "dark", choice: "shipped" | "own" | "none") =>
  render(
    <MantineProvider forceColorScheme={scheme} env="test">
      <Background choice={choice} version={1} />
    </MantineProvider>,
  );

describe("the background", () => {
  it("references no image at all in dark mode", () => {
    renderIn("dark", "shipped");
    expect(screen.getByTestId("background")).toHaveAttribute("data-image", "none");
    expect(screen.getByTestId("background").style.backgroundImage).toBe("");
  });

  it("shows the shipped image, the person's own, or none in light mode", () => {
    const { unmount } = renderIn("light", "shipped");
    expect(screen.getByTestId("background").dataset["image"]).toMatch(/background-light/);
    unmount();
    const own = renderIn("light", "own");
    expect(screen.getByTestId("background").dataset["image"]).toBe("/api/settings/background?v=1");
    own.unmount();
    renderIn("light", "none");
    expect(screen.getByTestId("background")).toHaveAttribute("data-image", "none");
  });
});
