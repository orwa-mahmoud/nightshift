import { describe, expect, it } from "vitest";
import { clampZoom, pinchZoom, swipeStep, ZOOM_MAX, ZOOM_MIN, zoomBy, ZOOM_STEP } from "./evidence-zoom";

describe("zoom and swipe of the evidence viewer", () => {
  it("keeps zoom between the smallest and the largest, and a pinch follows the fingers", () => {
    expect(clampZoom(0.2)).toBe(ZOOM_MIN);
    expect(clampZoom(ZOOM_MAX + 1)).toBe(ZOOM_MAX);
    expect(zoomBy(ZOOM_MIN, ZOOM_STEP)).toBe(ZOOM_STEP);
    expect(pinchZoom(2, 10, 20)).toBe(4);
    expect(pinchZoom(2, 4, 20)).toBe(2);
  });

  it("steps with a swipe in the direction the eye reads, and ignores a short drag", () => {
    expect(swipeStep(-60, false)).toBe(1);
    expect(swipeStep(60, false)).toBe(-1);
    expect(swipeStep(-60, true)).toBe(-1);
    expect(swipeStep(60, true)).toBe(1);
    expect(swipeStep(-20, false)).toBe(0);
  });
});
