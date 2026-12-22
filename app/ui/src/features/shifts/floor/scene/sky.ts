import { Color } from "three";

/** How the workshop is lit at one hour: the sky behind it, its light, and how far its lamps are up. */
export interface Sky {
  readonly top: Color;
  readonly bottom: Color;
  readonly light: Color;
  /** What falls from the whole of it: its own colour, washed out. */
  readonly above: Color;
  readonly strength: number;
  readonly ambient: number;
  /** 0 by day, 1 at night. */
  readonly lamps: number;
}

type Stop = readonly [hour: number, top: string, bottom: string, light: string, strength: number, ambient: number, lamps: number];

/** The day from midnight to midnight: night, dawn, day, dusk and night again. */
const STOPS: readonly Stop[] = [
  [0, "#10163a", "#2f2a63", "#9db2ff", 0.9, 0.75, 1],
  [4.5, "#1a2350", "#54407f", "#a8b4ff", 0.95, 0.8, 1],
  [6.5, "#6f7fd0", "#ffb48f", "#ffc9a1", 1.7, 1, 0.45],
  [9, "#9fc5ff", "#eaf3ff", "#fff3df", 2.3, 1.25, 0],
  [16, "#93bdfb", "#e8f1ff", "#fff0d6", 2.3, 1.25, 0],
  [18.5, "#5a5fb8", "#ff9f86", "#ffb58b", 1.7, 1, 0.5],
  [20.5, "#1c2252", "#5a3f7d", "#a9b4ff", 1, 0.8, 1],
  [24, "#10163a", "#2f2a63", "#9db2ff", 0.9, 0.75, 1],
];
const MINUTES = 60;
const WHITE = new Color("#ffffff");
const WASHED = 0.72;

const mix = (from: number, to: number, share: number): number => from + (to - from) * share;
const blend = (from: string, to: string, share: number): Color => new Color(from).lerp(new Color(to), share);

/** The sky at a moment, on the person's own clock. */
export const skyAt = (time: number): Sky => {
  const date = new Date(time);
  const hour = date.getHours() + date.getMinutes() / MINUTES;
  const next = Math.max(1, STOPS.findIndex(([at]) => at > hour));
  const from = STOPS[next - 1] ?? STOPS[0];
  const to = STOPS[next] ?? from;
  if (from === undefined || to === undefined) throw new Error("the sky has no hours");
  const share = to[0] === from[0] ? 0 : (hour - from[0]) / (to[0] - from[0]);
  return {
    top: blend(from[1], to[1], share),
    bottom: blend(from[2], to[2], share),
    light: blend(from[3], to[3], share),
    above: blend(from[1], to[1], share).lerp(WHITE, WASHED),
    strength: mix(from[4], to[4], share),
    ambient: mix(from[5], to[5], share),
    lamps: mix(from[6], to[6], share),
  };
};

/** The stars over a night sky, as faint as its lamps are low. */
const starsOf = (lamps: number): string => {
  const star = (x: number, y: number, size: number, alpha: number) => `radial-gradient(${String(size)}px ${String(size)}px at ${String(x)}% ${String(y)}%, rgb(255 255 255 / ${(alpha * lamps).toFixed(2)}), transparent)`;
  return [star(8, 12, 2, 0.9), star(17, 30, 1.5, 0.7), star(29, 9, 2.5, 0.8), star(41, 22, 1.5, 0.6), star(53, 7, 2, 0.9), star(64, 26, 1.5, 0.7), star(73, 12, 2.5, 0.9), star(84, 31, 1.5, 0.6), star(92, 14, 2, 0.8), star(35, 38, 1.2, 0.5), star(79, 41, 1.2, 0.5), star(4, 44, 1.5, 0.5)].join(", ");
};

/** The sky as a page background, behind the scene. */
export const skyBackground = (sky: Sky): string => `${starsOf(sky.lamps)}, linear-gradient(to bottom, #${sky.top.getHexString()}, #${sky.bottom.getHexString()})`;
