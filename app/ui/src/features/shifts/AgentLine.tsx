import type { ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Anchor, Group, Text } from "@mantine/core";
import { projectShiftPath } from "@shared/project-tabs";
import { plainText, parseInline } from "@shared/markdown/parse";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { useAgentPlace } from "./agent-place";

/** On the page of one agent: its role, its item by number and the shift it works in, which the link opens. Nothing on a shift's own page. */
export const AgentLine = ({ projectId, agent }: Readonly<{ projectId: string; agent: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { who, shift } = useAgentPlace(projectId, agent);
  if (agent.parentId === null) return null;
  return (
    <Group gap="sm" data-testid="agent-line">
      <Text fw={600}>{who}</Text>
      <Anchor component={Link} to={projectShiftPath(projectId, agent.parentId)} size="sm">
        {t("agentPage.shift", { title: shift === undefined ? agent.parentId : plainText(parseInline(shift.title)) })}
      </Anchor>
    </Group>
  );
};
