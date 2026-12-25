import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { BackArrow, OnwardArrow, OpenArrow } from "./reading-arrows";

const drawn = (dir: "ltr" | "rtl"): (string | undefined)[] => {
  const { unmount } = renderWithProviders(
    <div data-testid="arrows">
      <OpenArrow open={false} size={16} />
      <OpenArrow open size={16} />
      <BackArrow size={16} />
      <OnwardArrow size={16} />
    </div>,
    { dir },
  );
  const names = [...screen.getByTestId("arrows").querySelectorAll("svg")].map((icon) => /icon-((?:arrow|chevron)-[a-z]+)/.exec(icon.getAttribute("class") ?? "")?.[1]);
  unmount();
  return names;
};

describe("arrows that follow the way words are read", () => {
  it("point the other way where words are read from the right", () => {
    expect(drawn("ltr")).toEqual(["chevron-right", "chevron-down", "arrow-left", "arrow-right"]);
    expect(drawn("rtl")).toEqual(["chevron-left", "chevron-down", "arrow-right", "arrow-left"]);
  });
});
