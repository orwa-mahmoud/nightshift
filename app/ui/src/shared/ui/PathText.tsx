import { Text, type TextProps } from "@mantine/core";
import classes from "./path-text.module.css";

/**
 * A file or folder path on one line. When it does not fit, its start gives way, so the last folders
 * stay readable; the whole path shows on hover.
 */
export const PathText = ({ path, ...text }: Readonly<{ path: string } & Omit<TextProps, "ff" | "truncate">>) => (
  <Text ff="monospace" className={classes.tail} title={path} {...text}>
    <bdi dir="ltr">{path}</bdi>
  </Text>
);
