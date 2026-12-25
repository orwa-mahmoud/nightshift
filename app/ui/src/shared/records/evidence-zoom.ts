/** How far a picture may be zoomed, and how a step, a wheel and a swipe change it. */
export const ZOOM_MIN = 1;
export const ZOOM_MAX = 8;
export const ZOOM_STEP = 1.25;
/** How much one pixel of wheel travel multiplies the zoom, as an exponent of e. */
export const WHEEL_ZOOM = 0.002;
/** The shortest pinch the viewer treats as a pinch, in pixels between the two pointers. */
export const PINCH_MIN = 8;
/** How far a finger must travel, in pixels, before a swipe steps to the next piece of evidence. */
export const SWIPE_DISTANCE = 48;

/** A zoom kept between the smallest and the largest the viewer allows. */
export const clampZoom = (value: number): number => Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, value));

/** The zoom after multiplying it by `factor`. */
export const zoomBy = (current: number, factor: number): number => clampZoom(current * factor);

/** The factor a wheel step asks for: scrolling up zooms in. */
export const wheelFactor = (deltaY: number): number => Math.exp(-deltaY * WHEEL_ZOOM);

/** The zoom a pinch asks for, from the zoom and the finger distance when the pinch began. */
export const pinchZoom = (startZoom: number, startDistance: number, distance: number): number =>
  startDistance < PINCH_MIN ? startZoom : clampZoom(startZoom * (distance / startDistance));

/**
 * Which way a swipe steps: 1 for the next piece, -1 for the previous, 0 when the finger did not
 * travel far enough. In a right-to-left language the swipe follows the eye, as the arrow keys do.
 */
export const swipeStep = (dx: number, rtl: boolean): -1 | 0 | 1 => {
  if (Math.abs(dx) < SWIPE_DISTANCE) return 0;
  const forward = rtl ? dx > 0 : dx < 0;
  return forward ? 1 : -1;
};

/** The distance between two pointers. */
export const pointerDistance = (ax: number, ay: number, bx: number, by: number): number => Math.hypot(ax - bx, ay - by);
