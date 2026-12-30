import { Collapse, Group, Stack, Title, UnstyledButton } from "@mantine/core";
import { OpenArrow } from "./reading-arrows";
import { type ReactNode, useState } from "react";

/** Where a path the server names shows on screen: its place in the project, as the person reads it. */
export type Where = (path: string) => string;

/** A titled part of a section. */
export const Part = ({ title, children }: Readonly<{ title: string; children: ReactNode }>) => (
  <Stack gap="xs">
    <Title order={3} size="h6">
      {title}
    </Title>
    {children}
  </Stack>
);

/** A part few people open: its title, and what it holds one click away. */
export const Fold = ({ title, startsOpen = false, children }: Readonly<{ title: string; startsOpen?: boolean; children: ReactNode }>) => {
  const [open, setOpen] = useState(startsOpen);
  return (
    <Stack gap="xs">
      <UnstyledButton aria-expanded={open} onClick={() => { setOpen(!open); }} style={{ alignSelf: "flex-start" }}>
        <Group gap={6} wrap="nowrap">
          <OpenArrow open={open} size={16} />
          <Title order={3} size="h6">
            {title}
          </Title>
        </Group>
      </UnstyledButton>
      <Collapse expanded={open}>
        <Stack gap="md" ps={22}>{children}</Stack>
      </Collapse>
    </Stack>
  );
};
