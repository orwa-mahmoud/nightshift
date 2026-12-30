import { CORNERS, DENSITIES, HEX_COLOR, TEXT_SCALE, type AccentColor, type AppAppearance, type Corners, type Density } from "@contracts/settings";
import { Alert, Autocomplete, Badge, createTheme, type CSSVariablesResolver, DEFAULT_THEME, getPrimaryShade, isLightColor, type MantineColorsTuple, type MantinePrimaryShade, type MantineTheme, Menu, Modal, MultiSelect, NumberInput, Popover, rem, Select, Table, TagsInput } from "@mantine/core";
import { takeEveryDigit } from "./digits";
import { MONO_STACK, SCRIPT_FONTS } from "./fonts";
import { darkerShade, readableOn, shadesOf, WHITE } from "./palette";
import table from "./table.module.css";

/** The theme's names for the person's main and second colours. */
const ACCENT = "accent";
const SECONDARY = "secondary";

/** The room a window's title and buttons take over what scrolls between them, so a field the keyboard moves to is never under either. */
const DIALOG_ENDS = rem(88);

/** The colour of a menu's action that takes something away: a menu writes its words in the colour itself, so it is the readable one. */
export const REMOVES = "var(--mantine-color-red-text)";

/** Root variables the person's look sets: every font size is multiplied by the first, every fixed corner by the second. */
const TEXT_SCALE_VAR = "--app-text-scale";
export const CORNER_SCALE_VAR = "--app-corner-scale";

/** How much each corner choice rounds the theme's radii, and each density its spacing. */
export const CORNER_SCALE: Readonly<Record<Corners, number>> = { [CORNERS.sharp]: 0.25, [CORNERS.standard]: 1, [CORNERS.round]: 1.5 };
const DENSITY_SCALE: Readonly<Record<Density, number>> = { [DENSITIES.compact]: 0.75, [DENSITIES.comfortable]: 1, [DENSITIES.spacious]: 1.25 };

/** The theme's radii and spacing at their standard sizes, in pixels. */
const RADIUS_PX = { xs: 2, sm: 4, md: 8, lg: 16, xl: 32 } as const;
const SPACING_PX = { xs: 10, sm: 12, md: 16, lg: 20, xl: 32 } as const;

/** Sets the text size on the page root, as a percent; the app's every font size follows at once. */
export const applyTextScale = (percent: number): void => {
  document.documentElement.style.setProperty(TEXT_SCALE_VAR, String(percent / TEXT_SCALE.default));
};

type SizeSteps<T> = Readonly<Record<"xs" | "sm" | "md" | "lg" | "xl", T>>;

const scaledSizes = (sizes: SizeSteps<number>, factor: number): SizeSteps<string> => ({
  xs: rem(sizes.xs * factor),
  sm: rem(sizes.sm * factor),
  md: rem(sizes.md * factor),
  lg: rem(sizes.lg * factor),
  xl: rem(sizes.xl * factor),
});

/** A ready-made colour's shade for filled controls: 7 in dark keeps white text above 4.5:1 and reads brighter than 8. */
const NAMED_SHADE: MantinePrimaryShade = { light: 6, dark: 7 };

/** The type scale, in pixels: captions, meta and code, interface, chat and reading, headings, and large figures. */
export const TYPE_SCALE = { caption: 12, meta: 13, interface: 14, reading: 16, heading: 20, headingLarge: 24, figure: 28 } as const;

/**
 * The dark scheme's neutrals, lightest first: a deep blue-slate base that any accent sits on,
 * rather than a flat grey. Text (0) and dimmed text (2) stay above 4.5:1 on the page (7) and on a
 * panel (6); borders sit at 4, wells at 8.
 */
const DARK: MantineColorsTuple = ["#d5d9e5", "#b4bacb", "#8e95aa", "#6b7289", "#3d4356", "#303545", "#232734", "#181b24", "#12141b", "#0c0e13"];

/** A size on the type scale, grown or shrunk by the person's text size. */
export const scaledText = (pixels: number): string => `calc(${rem(pixels)} * var(${TEXT_SCALE_VAR}, 1))`;

/** A scale for one accent: a ready-made one by name, or ten shades built from the person's own colour. */
const scaleOf = (colour: AccentColor): { shades: MantineColorsTuple; shade: MantinePrimaryShade } => {
  if (!HEX_COLOR.test(colour)) return { shades: DEFAULT_THEME.colors[colour] ?? DEFAULT_THEME.colors.indigo, shade: NAMED_SHADE };
  const { shades, index } = shadesOf(colour);
  return { shades, shade: { light: index, dark: darkerShade(index) } };
};

/** The room a menu leaves to the edge of the window. */
const MENU_EDGE_PX = 5;

/** Marks the chosen words of a list that can be searched, so typing replaces them; an open list is already being searched. */
const selectChosen = (field: HTMLInputElement): void => {
  if (!field.readOnly && field.getAttribute("aria-expanded") !== "true") field.select();
};

/**
 * The theme for the person's look: their colours, corners and room, with the close buttons named in their language. The main colour is `accent`, the second `secondary`; every
 * part of the app reads them by those names, so a change of colour reaches all of it at once.
 */
export const themeWith = ({ colors, corners, density }: Pick<AppAppearance, "colors" | "corners" | "density">, closeLabel: string) => {
  const primary = scaleOf(colors.primary);
  return createTheme({
    primaryColor: ACCENT,
    primaryShade: primary.shade,
    /** A filled control picks dark or light text by its colour, so any accent stays readable. */
    autoContrast: true,
    colors: { dark: DARK, [ACCENT]: primary.shades, [SECONDARY]: scaleOf(colors.secondary).shades },
    fontFamily: "var(--app-font-family)",
    fontFamilyMonospace: MONO_STACK,
    fontSizes: {
      xs: scaledText(TYPE_SCALE.caption),
      sm: scaledText(TYPE_SCALE.meta),
      md: scaledText(TYPE_SCALE.interface),
      lg: scaledText(TYPE_SCALE.reading),
      xl: scaledText(TYPE_SCALE.heading),
    },
    headings: {
      fontFamily: "var(--app-font-family)",
      fontWeight: "600",
      sizes: {
        h1: { fontSize: scaledText(TYPE_SCALE.headingLarge) },
        h2: { fontSize: scaledText(TYPE_SCALE.heading) },
        h3: { fontSize: scaledText(TYPE_SCALE.reading) },
        h4: { fontSize: scaledText(TYPE_SCALE.interface) },
      },
    },
    radius: scaledSizes(RADIUS_PX, CORNER_SCALE[corners]),
    spacing: scaledSizes(SPACING_PX, DENSITY_SCALE[density]),
    defaultRadius: "md",
    /** Animations already stop when the system asks for less motion; the person's own choice adds to that. */
    respectReducedMotion: true,
    other: { latinStack: SCRIPT_FONTS.latin.stack },
    components: {
      /** A badge is a short label: in a crowded row the text beside it gives way, never the badge. */
      Badge: Badge.extend({ defaultProps: { variant: "light" }, styles: { root: { flexShrink: 0 } } }),
      /** Every table in the app, the lists' and the small ones inside a page, has this one look. */
      Table: Table.extend({ classNames: { ...(table.table === undefined ? {} : { table: table.table }), ...(table.head === undefined ? {} : { th: table.head }) } }),
      /** A note that can be closed has an icon for it; its name is what a screen reader says for it. A long line inside scrolls or wraps there, and never makes the note wider than its place. */
      Alert: Alert.extend({ defaultProps: { closeButtonLabel: closeLabel }, styles: { body: { minWidth: 0 } } }),
      /** A dialog's name is its largest heading. Its close button is an icon; its name is what a screen reader says for it. */
      Modal: Modal.extend({ defaultProps: { radius: "lg", centered: true, closeButtonProps: { "aria-label": closeLabel } }, styles: { title: { fontSize: "var(--mantine-font-size-lg)", fontWeight: 600, lineHeight: "var(--mantine-line-height)" }, content: { scrollPaddingBlock: DIALOG_ENDS } } }),
      /** A window that opens beside its button keeps within the page of a narrow phone, whatever width it asks for. */
      Popover: Popover.extend({ styles: { dropdown: { maxWidth: "calc(100vw - 2 * var(--mantine-spacing-md))" } } }),
      /** A menu longer than the room beside its button scrolls, so its last entries stay in reach on a low screen. */
      Menu: Menu.extend({ defaultProps: { middlewares: { flip: true, shift: true, size: { padding: MENU_EDGE_PX } } }, styles: { dropdown: { overflowY: "auto" } } }),
      /** A list opens when the person presses its field or types in it, never because a dialog put the focus there. What they type then looks for a choice in place of the chosen one, and Enter takes the first that fits. */
      Select: Select.extend({ defaultProps: { openOnFocus: false, selectFirstOptionOnChange: true, onFocus: ({ currentTarget }) => { selectChosen(currentTarget); }, onClick: ({ currentTarget }) => { selectChosen(currentTarget); } } }),
      MultiSelect: MultiSelect.extend({ defaultProps: { openOnFocus: false, selectFirstOptionOnChange: true } }),
      Autocomplete: Autocomplete.extend({ defaultProps: { openOnFocus: false } }),
      /** A number can be typed with the digits of the person's own keyboard. */
      NumberInput: NumberInput.extend({ defaultProps: { onChangeCapture: takeEveryDigit } }),
      TagsInput: TagsInput.extend({ defaultProps: { openOnFocus: false } }),
    },
  });
};

/** The deepest tone of a light page that text stands on, outside every panel. */
const LIGHT_PAGE = "#d8daf8";

/** The grounds of filled controls: as dark as the white words on them need. One that carries dark words keeps its colour. */
const filledGrounds = (theme: MantineTheme, scheme: "light" | "dark"): Record<string, string> => {
  const shade = getPrimaryShade(theme, scheme);
  return Object.fromEntries(
    Object.entries(theme.colors)
      .filter(([, shades]) => !isLightColor(shades[shade], theme.luminanceThreshold))
      .map(([name, shades]) => [`--mantine-color-${name}-filled`, readableOn(shades[shade], WHITE)]),
  );
};

/** The words written in a colour, in the light scheme: dark enough for the tint behind a badge or a button, and for a panel. */
const colouredTexts = (theme: MantineTheme): Record<string, string> => {
  const { colors } = theme;
  const shade = getPrimaryShade(theme, "light");
  return Object.fromEntries(
    Object.entries(colors).flatMap(([name, shades]) => {
      const onPanel = readableOn(shades[shade], colors.gray[0]);
      return [[`--mantine-color-${name}-light-color`, readableOn(shades[9], shades[1])], [`--mantine-color-${name}-text`, onPanel], [`--mantine-color-${name}-outline`, onPanel]];
    }),
  );
};

/** The shade the dark scheme writes a colour's words in, before it is made light enough to read. */
const DARK_TEXT_SHADE = 4;

/** The words written in a colour, in the dark scheme: light enough for a panel. */
const colouredTextsInTheDark = ({ colors }: MantineTheme): Record<string, string> =>
  Object.fromEntries(Object.entries(colors).map(([name, shades]) => [`--mantine-color-${name}-text`, readableOn(shades[DARK_TEXT_SHADE], colors.dark[6])]));

/**
 * White words on a filled control, and words and links in a colour, are readable in both schemes. In
 * the light scheme quiet text, errors and the words on a tint are dark enough to read. In the dark scheme a field and a switch sit in
 * a well darker than the panel around them, so a panel stays the raised surface and a control reads as
 * something to fill in or pick from.
 */
export const cssVariablesResolver: CSSVariablesResolver = (theme) => ({
  variables: {},
  light: {
    ...filledGrounds(theme, "light"),
    ...colouredTexts(theme),
    "--mantine-color-dimmed": readableOn(theme.colors.gray[6], LIGHT_PAGE),
    "--mantine-color-placeholder": readableOn(theme.colors.gray[6], theme.colors.gray[0]),
    "--mantine-color-anchor": readableOn(theme.colors[theme.primaryColor]?.[getPrimaryShade(theme, "light")] ?? theme.colors.dark[9], LIGHT_PAGE),
    "--mantine-color-error": "var(--mantine-color-red-text)",
  },
  dark: {
    ...filledGrounds(theme, "dark"),
    ...colouredTextsInTheDark(theme),
    "--mantine-color-anchor": `var(--mantine-color-${theme.primaryColor}-text)`,
    "--mantine-color-default": "var(--mantine-color-dark-8)",
    "--mantine-color-default-hover": "var(--mantine-color-dark-5)",
    "--mantine-color-default-border": "var(--mantine-color-dark-4)",
    "--mantine-color-error": "var(--mantine-color-red-text)",
  },
});
