import { describe, expect, it } from "vitest";
import { type Box, boxesOf, WHOLE } from "./treemap";

const area = ({ width, height }: Box): number => width * height;

describe("the boxes of a treemap", () => {
  it("gives each weight its share of the picture, inside it and apart from the others", () => {
    const weights = [600, 300, 60, 30, 10];
    const boxes = boxesOf(weights, WHOLE, 2.4);
    boxes.forEach((box, at) => { expect(area(box) / 100).toBeCloseTo((weights[at] ?? 0) / 10, 5); });
    for (const { x, y, width, height } of boxes) {
      expect(Math.min(x, y)).toBeGreaterThanOrEqual(-1e-9);
      expect(Math.max(x + width, y + height)).toBeLessThanOrEqual(100 + 1e-9);
    }
    const overlaps = boxes.some((one, at) => boxes.slice(at + 1).some((other) => Math.min(one.x + one.width, other.x + other.width) - Math.max(one.x, other.x) > 1e-6 && Math.min(one.y + one.height, other.y + other.height) - Math.max(one.y, other.y) > 1e-6));
    expect(overlaps).toBe(false);
  });

  it("answers a weight of nothing with a box of no size, and nothing at all with no boxes", () => {
    expect(boxesOf([5, 0], WHOLE, 1).map(area)).toEqual([10_000, 0]);
    expect(boxesOf([0], WHOLE, 1).map(area)).toEqual([0]);
    expect(boxesOf([], WHOLE, 1)).toEqual([]);
  });
});
