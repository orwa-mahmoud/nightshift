import { colorsTuple, type MantineColorShade, type MantineColorsTuple } from "@mantine/core";

/** A colour in OKLCH: perceived lightness 0–1, chroma, and hue in degrees. */
interface Oklch {
  readonly l: number;
  readonly c: number;
  readonly h: number;
}

/** The shades of a scale, lightest first. */
const SHADE_NUMBERS: readonly MantineColorShade[] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
/** The lightness of each shade, lightest first, close to the theme's ready-made scales. */
const LIGHTNESS = [0.97, 0.93, 0.87, 0.8, 0.73, 0.66, 0.59, 0.52, 0.45, 0.38] as const;
/** How much of the picked colour's chroma each shade keeps: the palest and darkest are quieter. */
const CHROMA = [0.12, 0.25, 0.45, 0.65, 0.82, 0.94, 1, 1, 0.95, 0.88] as const;
/** Chroma is lowered by this step until a shade fits the screen's colours. */
const CHROMA_STEP = 0.005;
const HEX_PAIR = 16;
const CHANNEL_MAX = 255;
const DEGREES = 180;

const toLinear = (channel: number): number => (channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4);
const fromLinear = (channel: number): number => (channel <= 0.0031308 ? channel * 12.92 : 1.055 * channel ** (1 / 2.4) - 0.055);

const hexChannels = (hex: string): [number, number, number] => {
  const value = Number.parseInt(hex.slice(1), HEX_PAIR);
  return [(value >> 16) & CHANNEL_MAX, (value >> 8) & CHANNEL_MAX, value & CHANNEL_MAX].map((channel) => toLinear(channel / CHANNEL_MAX)) as [number, number, number];
};

/** sRGB `#rrggbb` to OKLCH, by Björn Ottosson's OKLab matrices. */
export const hexToOklch = (hex: string): Oklch => {
  const [r, g, b] = hexChannels(hex);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const lightness = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  return { l: lightness, c: Math.hypot(a, bb), h: (Math.atan2(bb, a) * DEGREES) / Math.PI };
};

/** OKLCH to linear sRGB; a channel outside 0–1 means the colour does not fit the screen. */
const oklchToLinear = ({ l, c, h }: Oklch): [number, number, number] => {
  const a = c * Math.cos((h * Math.PI) / DEGREES);
  const b = c * Math.sin((h * Math.PI) / DEGREES);
  const lp = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const mp = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const sp = (l - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * lp - 3.3077115913 * mp + 0.2309699292 * sp,
    -1.2684380046 * lp + 2.6097574011 * mp - 0.3413193965 * sp,
    -0.0041960863 * lp - 0.7034186147 * mp + 1.707614701 * sp,
  ];
};

const fits = (channels: readonly number[]): boolean => channels.every((channel) => channel >= 0 && channel <= 1);

/** The colour as `#rrggbb`, its chroma lowered until it fits the screen, so its hue and lightness hold. */
export const oklchToHex = (colour: Oklch): string => {
  let chroma = colour.c;
  let channels = oklchToLinear(colour);
  while (!fits(channels) && chroma > 0) {
    chroma = Math.max(0, chroma - CHROMA_STEP);
    channels = oklchToLinear({ ...colour, c: chroma });
  }
  return `#${channels
    .map((channel) => Math.round(Math.min(1, Math.max(0, fromLinear(channel))) * CHANNEL_MAX).toString(HEX_PAIR).padStart(2, "0"))
    .join("")}`;
};

/**
 * Ten shades for a colour the person picked, lightest first, in its own hue. The picked colour is
 * kept exactly as the shade closest to it in lightness, which `index` names, so a button shows the
 * colour that was picked.
 */
export const shadesOf = (hex: string): { shades: MantineColorsTuple; index: MantineColorShade } => {
  const picked = hexToOklch(hex);
  const distance = (shade: MantineColorShade): number => Math.abs(LIGHTNESS[shade] - picked.l);
  const index = SHADE_NUMBERS.reduce((nearest, shade) => (distance(shade) < distance(nearest) ? shade : nearest));
  const shades = SHADE_NUMBERS.map((shade) => (shade === index ? hex : oklchToHex({ l: LIGHTNESS[shade], c: picked.c * CHROMA[shade], h: picked.h })));
  return { shades: colorsTuple(shades), index };
};

export const WHITE = "#ffffff";
const BLACK = "#000000";

/** The least contrast small text needs to be read with ease, by WCAG's formula. */
export const READABLE_CONTRAST = 4.5;
/** Lightness is changed by this step until a text can be read. */
const LIGHTNESS_STEP = 0.01;

const luminance = (hex: string): number => {
  const [r, g, b] = hexChannels(hex);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};

/** The contrast between two colours: 1 for the same one, 21 for black on white. */
export const contrastOf = (one: string, other: string): number => {
  const [dark, light] = [luminance(one), luminance(other)].toSorted((left, right) => left - right) as [number, number];
  return (light + 0.05) / (dark + 0.05);
};

/**
 * The colour of a text on `ground`: `hex` itself, or as much darker in the same hue as it takes to be
 * read, and as much lighter on a ground where white is read better than black.
 */
export const readableOn = (hex: string, ground: string): string => {
  const step = contrastOf(WHITE, ground) > contrastOf(BLACK, ground) ? LIGHTNESS_STEP : -LIGHTNESS_STEP;
  let text = hex;
  for (let colour = hexToOklch(hex); contrastOf(text, ground) < READABLE_CONTRAST && colour.l >= 0 && colour.l <= 1; colour = { ...colour, l: colour.l + step }) {
    text = oklchToHex(colour);
  }
  return text;
};

/** The next darker shade, staying on the darkest. */
export const darkerShade = (shade: MantineColorShade): MantineColorShade => SHADE_NUMBERS[shade + 1] ?? shade;
