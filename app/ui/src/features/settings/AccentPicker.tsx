import { HEX_COLOR, isAccentColor, NAMED_COLORS, type AccentColor, type NamedColor } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { CheckIcon, ColorPicker, ColorSwatch, DEFAULT_THEME, Group, isLightColor, Popover, Stack, TextInput, Tooltip } from "@mantine/core";
import { IconPlus } from "@tabler/icons-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import classes from "./settings.module.css";

/** The shade a ready-made colour shows as on its swatch: the one its filled controls use. */
const SWATCH_SHADE = 6;

const swatchOf = (name: NamedColor): string => DEFAULT_THEME.colors[name][SWATCH_SHADE];

/** The colour as `#rrggbb`, for the field: a ready-made one shows its swatch's colour. */
const hexOf = (colour: AccentColor): string => {
  const named = NAMED_COLORS.find((name) => name === colour);
  return named === undefined ? colour : swatchOf(named);
};

interface Props {
  readonly value: AccentColor;
  readonly onChange: (colour: AccentColor) => void;
  readonly labelId: string;
}

/** The swatch a person opens to mix their own colour: a colour wheel, or their colour once chosen. */
const OWN_SWATCH = "conic-gradient(from 90deg, #fa5252, #fab005, #40c057, #15aabf, #4c6ef5, #be4bdb, #fa5252)";

/**
 * One accent: a ready-made colour from the swatches, or any colour of the person's own from the last
 * swatch, which opens a colour picker and a `#rrggbb` field. A colour is saved once the person lets
 * go of it, not at every step of a drag.
 */
export const AccentPicker = ({ value, onChange, labelId }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const [mixing, setMixing] = useState(hexOf(value));
  /** The code in the field is no colour, and the person has left it so. */
  const [refused, setRefused] = useState(false);
  useEffect(() => { setMixing(hexOf(value)); setRefused(false); }, [value]);
  const own = HEX_COLOR.test(value);
  const mix = (colour: string) => {
    setMixing(colour);
    setRefused(false);
  };
  const saveOwn = (colour: string) => {
    const hex = colour.toLowerCase();
    const isColour = HEX_COLOR.test(hex) && isAccentColor(hex);
    setRefused(!isColour);
    if (isColour && hex !== hexOf(value)) onChange(hex);
  };
  /** A picker closed on a code that is no colour opens again on the colour in use. */
  const leave = () => {
    if (HEX_COLOR.test(mixing.toLowerCase())) saveOwn(mixing);
    else mix(hexOf(value));
  };
  const markOf = (colour: string) => <CheckIcon size={11} color={isLightColor(colour) ? "var(--mantine-color-black)" : "var(--mantine-color-white)"} />;
  return (
    <Group gap={5} role="radiogroup" aria-labelledby={labelId}>
      {NAMED_COLORS.map((name) => {
        const chosen = value === name;
        return (
          <Tooltip key={name} label={t(`colors.names.${name}`)}>
            <ColorSwatch
              component="button"
              type="button"
              role="radio"
              aria-checked={chosen}
              aria-label={t(`colors.names.${name}`)}
              color={swatchOf(name)}
              size={24}
              className={classes.swatch}
              onClick={() => { if (!chosen) onChange(name); }}
            >
              {chosen && markOf(swatchOf(name))}
            </ColorSwatch>
          </Tooltip>
        );
      })}
      <Popover position="bottom-end" shadow="md" withArrow trapFocus onClose={leave}>
        <Tooltip label={t("colors.custom")}>
          <Popover.Target>
            <ColorSwatch
              component="button"
              type="button"
              role="radio"
              aria-checked={own}
              aria-label={t("colors.custom")}
              color={own ? value : "transparent"}
              style={own ? undefined : { backgroundImage: OWN_SWATCH }}
              size={24}
              withShadow={false}
              className={classes.swatch}
            >
              {own ? markOf(value) : <IconPlus size={12} color="var(--mantine-color-white)" stroke={3} />}
            </ColorSwatch>
          </Popover.Target>
        </Tooltip>
        <Popover.Dropdown>
          <Stack gap="sm" w={232}>
            <ColorPicker format="hex" fullWidth value={mixing} onChange={mix} onChangeEnd={saveOwn} aria-label={t("colors.custom")} />
            <TextInput
              aria-label={t("colors.hex")}
              dir="ltr"
              leftSection={<ColorSwatch color={HEX_COLOR.test(mixing.toLowerCase()) ? mixing : "transparent"} size={16} />}
              value={mixing}
              error={refused ? t("colors.hexNeeded") : undefined}
              onChange={(event) => { mix(event.currentTarget.value.trim()); }}
              onBlur={() => { saveOwn(mixing); }}
              onKeyDown={(event) => { if (event.key === "Enter") saveOwn(mixing); }}
            />
          </Stack>
        </Popover.Dropdown>
      </Popover>
    </Group>
  );
};
