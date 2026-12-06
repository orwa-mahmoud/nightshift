import { createTheme, rem } from "@mantine/core";
import { MONO_STACK, SCRIPT_FONTS } from "./fonts";

/** The type scale, in pixels: captions, meta and code, interface, chat and reading, headings. */
export const TYPE_SCALE = { caption: 12, meta: 13, interface: 14, reading: 16, heading: 20, headingLarge: 24 } as const;

export const theme = createTheme({
  primaryColor: "indigo",
  fontFamily: "var(--app-font-family)",
  fontFamilyMonospace: MONO_STACK,
  fontSizes: {
    xs: rem(TYPE_SCALE.caption),
    sm: rem(TYPE_SCALE.meta),
    md: rem(TYPE_SCALE.interface),
    lg: rem(TYPE_SCALE.reading),
    xl: rem(TYPE_SCALE.heading),
  },
  headings: {
    fontFamily: "var(--app-font-family)",
    fontWeight: "600",
    sizes: {
      h1: { fontSize: rem(TYPE_SCALE.headingLarge) },
      h2: { fontSize: rem(TYPE_SCALE.heading) },
      h3: { fontSize: rem(TYPE_SCALE.reading) },
      h4: { fontSize: rem(TYPE_SCALE.interface) },
    },
  },
  defaultRadius: "md",
  other: { latinStack: SCRIPT_FONTS.latin.stack },
});
