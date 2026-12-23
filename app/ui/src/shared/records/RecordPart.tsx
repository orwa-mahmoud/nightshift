import { Group, Paper, Stack, Text } from "@mantine/core";
import { IconAlertTriangle } from "@tabler/icons-react";
import type { ReactNode } from "react";

/**
 * One titled part of a record, as a card: a receipt's checks, a plan's gates, a morning page's
 * decisions. `part` names what it is, for the page's own tools and for tests. One that `warns` says
 * something its reader should not pass over.
 */
export const RecordPart = ({ title, part, aside, warns = false, children }: Readonly<{ title: string; part: string; aside?: ReactNode; warns?: boolean; children: ReactNode }>) => (
  <Paper withBorder radius="md" p="md" component="section" data-part={part} aria-label={title} {...(warns ? { role: "note", bg: "var(--mantine-color-yellow-light)" } : {})}>
    <Stack gap="sm">
      <Group justify="space-between" wrap="nowrap" gap="sm">
        <Group gap="xs" wrap="nowrap">
          {warns && <IconAlertTriangle size={16} color="var(--mantine-color-yellow-filled)" aria-hidden />}
          <Text component="h3" size="sm" fw={600} m={0}>
            {title}
          </Text>
        </Group>
        {aside}
      </Group>
      {children}
    </Stack>
  </Paper>
);

/** A label and what it says, as a record's header facts are written. */
export const Fact = ({ label, children }: Readonly<{ label: string; children: ReactNode }>) => (
  <Stack gap={0} miw={0}>
    <Text size="xs" c="dimmed">
      {label}
    </Text>
    <Text size="sm" component="div" style={{ overflowWrap: "anywhere" }}>
      {children}
    </Text>
  </Stack>
);
