import { Code, Paper, Stack, Title } from "@mantine/core";
import type { ReactNode } from "react";

/** A path, read left to right in every language, wrapped anywhere. */
export const PathText = ({ path }: Readonly<{ path: string }>) => (
  <Code dir="ltr" style={{ overflowWrap: "anywhere" }}>
    {path}
  </Code>
);

/** One listed thing, on its own bordered row. */
export const Row = ({ testId, children }: Readonly<{ testId: string; children: ReactNode }>) => (
  <Paper withBorder radius="md" p="sm" data-testid={testId}>
    <Stack gap={4}>{children}</Stack>
  </Paper>
);

/** A titled part of a section. */
export const Part = ({ title, children }: Readonly<{ title: string; children: ReactNode }>) => (
  <Stack gap="xs">
    <Title order={3} size="h6">
      {title}
    </Title>
    {children}
  </Stack>
);
