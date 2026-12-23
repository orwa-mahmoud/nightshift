import type { SensitiveKind, SensitivePath } from "@contracts/sharing";
import { NAMESPACES } from "@core/constants";
import { Folded } from "@shared/ui/Folded";
import { Badge, Code, Collapse, Group, Paper, Stack, Title, UnstyledButton } from "@mantine/core";
import { useShownPath } from "@shared/projects/use-shown-path";
import { IconChevronDown, IconChevronRight } from "@tabler/icons-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";

/** Where a path the server names shows on screen: its place in the project, as the person reads it. */
export type Where = (path: string) => string;

/** A path, read left to right in every language, wrapped anywhere, with the person's home folder as `~`. */
export const PathText = ({ path }: Readonly<{ path: string }>) => {
  const { shown, whole } = useShownPath(path);
  return (
    <Code dir="ltr" style={{ overflowWrap: "anywhere" }} {...whole}>
      {shown}
    </Code>
  );
};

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

/** A part few people open: its title, and what it holds one click away. */
export const Fold = ({ title, startsOpen = false, children }: Readonly<{ title: string; startsOpen?: boolean; children: ReactNode }>) => {
  const [open, setOpen] = useState(startsOpen);
  const Chevron = open ? IconChevronDown : IconChevronRight;
  return (
    <Stack gap="xs">
      <UnstyledButton aria-expanded={open} onClick={() => { setOpen(!open); }} style={{ alignSelf: "flex-start" }}>
        <Group gap={6} wrap="nowrap">
          <Chevron size={16} aria-hidden />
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

/** The files of shifts at work, which matter least of what should not be shared. */
const LEAST_GRAVE: SensitiveKind = "runtime";

/** Paths that would be shared and should not be, each with what it is: secrets and the like before the files of a shift at work. */
export const SensitiveList = ({ paths, where, testId }: Readonly<{ paths: readonly SensitivePath[]; where: Where; testId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  if (paths.length === 0) return null;
  const gravestFirst = [...paths.filter((one) => one.kind !== LEAST_GRAVE), ...paths.filter((one) => one.kind === LEAST_GRAVE)];
  return (
    <Part title={t("sharing.sensitive")}>
      <Folded items={gravestFirst}>
        {(one) => (
          <Row key={one.path} testId={testId}>
            <Group gap="xs" wrap="wrap">
              <PathText path={where(one.path)} />
              <Badge size="sm" color="red" variant="light" tt="none">
                {t(`sharing.sensitiveKinds.${one.kind}`)}
              </Badge>
            </Group>
          </Row>
        )}
      </Folded>
    </Part>
  );
};
