import { describe, expect, it } from "vitest";
import { DEFAULT_THEME } from "@mantine/core";
import { contrastOf, hexToOklch, oklchToHex, READABLE_CONTRAST, readableOn, shadesOf } from "./palette";

describe("a palette from one picked colour", () => {
  it("turns a colour into OKLCH and back without drifting", () => {
    for (const hex of ["#4c6ef5", "#e8590c", "#12b886", "#000000", "#ffffff"]) expect(oklchToHex(hexToOklch(hex))).toBe(hex);
  });

  it("keeps the picked colour exactly, at the shade nearest its lightness, between lighter and darker shades of its hue", () => {
    const { shades, index } = shadesOf("#e8590c");
    expect(shades).toHaveLength(10);
    expect(shades[index]).toBe("#e8590c");
    const lightness = shades.map((shade) => hexToOklch(shade).l);
    expect(lightness).toEqual(lightness.toSorted((left, right) => right - left));
    for (const shade of shades.slice(2, 9)) expect(Math.abs(hexToOklch(shade).h - hexToOklch("#e8590c").h)).toBeLessThan(6);
  });

  it("puts a very pale or very dark pick at the matching end", () => {
    expect(shadesOf("#f8f0ff").index).toBe(0);
    expect(shadesOf("#1a1030").index).toBe(9);
  });
});

describe("a text on a tint of its own colour", () => {
  it("can be read in every ready-made colour and in a picked one", () => {
    const scales = [...Object.values(DEFAULT_THEME.colors), shadesOf("#e8c20c").shades, shadesOf("#f8f0ff").shades];
    for (const shades of scales) expect(contrastOf(readableOn(shades[9], shades[1]), shades[1])).toBeGreaterThanOrEqual(READABLE_CONTRAST);
  });

  it("can be read on a dark panel, where it gets lighter", () => {
    const panel = "#232734";
    const scales = [...Object.values(DEFAULT_THEME.colors), shadesOf("#e8c20c").shades, shadesOf("#1a1030").shades];
    for (const shades of scales) expect(contrastOf(readableOn(shades[4], panel), panel)).toBeGreaterThanOrEqual(READABLE_CONTRAST);
  });

  it("keeps a colour that can be read already", () => {
    expect(readableOn("#364fc7", "#dbe4ff")).toBe("#364fc7");
  });
});
