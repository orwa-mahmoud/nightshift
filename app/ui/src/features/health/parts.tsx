import type { SensitiveKind, SensitivePath } from "@contracts/sharing";
import { NAMESPACES } from "@core/constants";
import { Folded } from "@shared/ui/Folded";
import { Badge, Collapse, Group, Stack, Title, UnstyledButton } from "@mantine/core";
import { ListRow, WrappedPath } from "@shared/ui/listed";
import { OpenArrow } from "@shared/ui/reading-arrows";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";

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
          <ListRow key={one.path} testId={testId}>
            <Group gap="xs" wrap="wrap">
              <WrappedPath path={where(one.path)} />
              <Badge size="sm" color="red" variant="light" tt="none">
                {t(`sharing.sensitiveKinds.${one.kind}`)}
              </Badge>
            </Group>
          </ListRow>
        )}
      </Folded>
    </Part>
  );
};
