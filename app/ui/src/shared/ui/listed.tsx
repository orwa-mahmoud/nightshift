import { Code, Stack, type StackProps, Text } from "@mantine/core";
import type { ReactNode } from "react";
import { useShownPath } from "../projects/use-shown-path";
import classes from "./listed.module.css";

/** A path read left to right in every language, the whole of it, wrapped anywhere, with the person's home folder as `~`. */
export const WrappedPath = ({ path }: Readonly<{ path: string }>) => {
  const { shown, whole } = useShownPath(path);
  return (
    <Code dir="ltr" style={{ overflowWrap: "anywhere" }} {...whole}>
      {shown}
    </Code>
  );
};

/** Folders and files under a line that says what becomes of them, each whole. */
export const PathList = ({ title, paths }: Readonly<{ title: string; paths: readonly string[] }>) => (
  <Stack gap={2}>
    <Text size="sm">{title}</Text>
    {paths.map((path) => (
      <Text key={path} size="xs" ff="monospace" style={{ overflowWrap: "anywhere" }}>
        <bdi dir="ltr">{path}</bdi>
      </Text>
    ))}
  </Stack>
);

/** One of several things listed in a card or a window, parted from the one before it by a line: a list in a card is not a pile of cards. */
export const ListRow = ({ testId, children, ...look }: Readonly<StackProps & { testId: string; children: ReactNode; [data: `data-${string}`]: string | number | boolean | undefined }>) => (
  <Stack gap={4} className={classes.row} data-testid={testId} {...look}>
    {children}
  </Stack>
);
