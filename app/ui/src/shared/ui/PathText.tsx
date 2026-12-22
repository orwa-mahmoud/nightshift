import { Text, type TextProps } from "@mantine/core";
import { useShownPath } from "../projects/use-shown-path";
import classes from "./path-text.module.css";

/**
 * A file or folder path on one line, with the person's home folder as `~`. When it does not fit, its
 * start gives way, so the last folders stay readable; the whole path shows on hover.
 */
export const PathText = ({ path, ...text }: Readonly<{ path: string } & Omit<TextProps, "ff" | "truncate">>) => {
  const { shown, whole } = useShownPath(path);
  return (
    <Text ff="monospace" className={classes.tail} {...whole} {...text}>
      <bdi dir="ltr">{shown}</bdi>
    </Text>
  );
};
