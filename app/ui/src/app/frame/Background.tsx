import shippedImage from "../../assets/background-light.webp";
import type { BackgroundChoice } from "@contracts/settings";
import { BACKGROUND_CHOICES, SETTINGS_PATHS } from "@contracts/settings";
import { useComputedColorScheme } from "@mantine/core";
import classes from "./frame.module.css";
import { classNames } from "@core/class-names";
import { withPass } from "@shared/api/session";

const imageFor = (choice: BackgroundChoice, version: number): string | undefined => {
  if (choice === BACKGROUND_CHOICES.shipped) return shippedImage;
  if (choice === BACKGROUND_CHOICES.own) return withPass(`${SETTINGS_PATHS.background}?v=${String(version)}`);
  return undefined;
};

/** The screen's background: the chosen image in light mode, a plain dark colour in dark mode. */
export const Background = ({ choice, version }: Readonly<{ choice: BackgroundChoice; version: number }>) => {
  const scheme = useComputedColorScheme("light");
  // In dark mode no image is referenced at all, so none is downloaded.
  const image = scheme === "light" ? imageFor(choice, version) : undefined;
  return (
    <div
      className={image === undefined ? classes.background : classNames(classes.background, classes.image)}
      style={image === undefined ? undefined : { backgroundImage: `url("${image}")` }}
      data-testid="background"
      data-image={image ?? "none"}
      aria-hidden
    />
  );
};
