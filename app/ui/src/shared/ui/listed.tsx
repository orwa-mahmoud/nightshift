import { Code, Paper, Stack, Text } from "@mantine/core";
import type { ReactNode } from "react";
import { useShownPath } from "../projects/use-shown-path";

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

/** One listed thing, on its own bordered row. */
export const ListRow = ({ testId, children }: Readonly<{ testId: string; children: ReactNode }>) => (
  <Paper withBorder radius="md" p="sm" data-testid={testId}>
    <Stack gap={4}>{children}</Stack>
  </Paper>
);
