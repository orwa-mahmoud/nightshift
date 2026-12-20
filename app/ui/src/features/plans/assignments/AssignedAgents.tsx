import type { AssignedAgents as Assigned } from "@contracts/plans";
import { AGENT_ROLES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Group, Text } from "@mantine/core";
import { IconUsers } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";

const ROLES = Object.values(AGENT_ROLES);

export const assignedInAll = (assigned: Assigned): number => ROLES.reduce((sum, role) => sum + assigned[role], 0);

/** How many agents a plan, or one item of it, is assigned to, and how many of them in each role. */
export const AssignedAgents = ({ assigned }: Readonly<{ assigned: Assigned }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const all = assignedInAll(assigned);
  if (all === 0) return null;
  const byRole = ROLES.filter((role) => assigned[role] > 0).map((role) => t(`agents.roles.${role}`, { count: assigned[role] }));
  return (
    <Group gap={6} wrap="nowrap" align="flex-start" data-testid="assigned-agents" data-count={all}>
      <IconUsers size={16} color="var(--mantine-color-dimmed)" style={{ flex: "none", marginTop: 1 }} aria-hidden />
      <Text size="xs" c="dimmed">
        <Text span size="xs" fw={500} c="var(--mantine-color-text)">
          {t("agents.assigned", { count: all })}
        </Text>
        {byRole.length > 0 && `: ${byRole.join(" · ")}`}
      </Text>
    </Group>
  );
};
