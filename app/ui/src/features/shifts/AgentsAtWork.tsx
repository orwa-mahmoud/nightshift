import { NAMESPACES } from "@core/constants";
import { Badge, Group, Stack, Text } from "@mantine/core";
import { IconUsers } from "@tabler/icons-react";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { type AtWork, byRole, headcount } from "./at-work";

/** How many agents work in each role, and how many subagents besides, each in words of its own. */
export const useRoleCounts = (): ((work: Pick<AtWork, "agents" | "subagents">) => readonly string[]) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return useCallback(
    ({ agents, subagents }) => [...byRole(agents).map(({ role, count }) => t(`atWork.roles.${role}`, { count })), ...(subagents === 0 ? [] : [t("atWork.subagents", { count: subagents })])],
    [t],
  );
};

/** How many agents work on a shift, or on one item of it, at this moment, and in which roles. */
export const AgentsAtWork = ({ work }: Readonly<{ work: AtWork }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const counts = useRoleCounts();
  const count = headcount(work);
  const nobody = work.waits ? t("floor.paused") : t("atWork.nobody");
  return (
    <Group gap={6} wrap="nowrap" align="flex-start" data-testid="agents-at-work" data-count={count}>
      <IconUsers size={16} color="var(--mantine-color-dimmed)" style={{ flex: "none", marginTop: 1 }} aria-hidden />
      {count === 0 ? (
        <Text size="xs" c="dimmed">{nobody}</Text>
      ) : (
        <Stack gap={6} miw={0}>
          <Text size="xs" fw={500}>{t("atWork.total", { count })}</Text>
          <Group component="ul" gap={6} m={0} p={0} style={{ listStyle: "none" }}>
            {counts(work).map((role) => (
              <Badge key={role} component="li" size="sm" variant="light" tt="none">{role}</Badge>
            ))}
          </Group>
        </Stack>
      )}
    </Group>
  );
};
