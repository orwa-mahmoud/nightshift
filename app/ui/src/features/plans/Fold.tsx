import { NAMESPACES } from "@core/constants";
import { Button, Collapse, Group, Stack, Text } from "@mantine/core";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";

/** One part of a form on a line: what holds now, and on demand the fields that change it. A part with a problem stays open. */
export const Fold = ({ label, name = label, says, problem = false, children }: Readonly<{
  label: string;
  /** What its button names for a screen reader, where several parts share a label. */
  name?: string;
  says: ReactNode;
  problem?: boolean;
  children: ReactNode;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const [opened, setOpened] = useState(false);
  const shown = opened || problem;
  const press = shown ? tCommon("actions.close") : t("changeRoles");
  return (
    <Stack gap="xs" data-testid="start-part">
      <Group justify="space-between" wrap="nowrap" align="flex-start" gap="sm">
        <Stack gap={2} miw={0}>
          <Text size="sm" fw={500}>
            {label}
          </Text>
          {!shown && (
            <Text size="xs" c="dimmed" component="div">
              {says}
            </Text>
          )}
        </Stack>
        <Button size="compact-xs" variant="subtle" style={{ flex: "none" }} aria-expanded={shown} disabled={problem} aria-label={`${press}: ${name}`} onClick={() => { setOpened(!shown); }}>
          {press}
        </Button>
      </Group>
      <Collapse expanded={shown}>{children}</Collapse>
    </Stack>
  );
};
