import type { ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { scaledText, TYPE_SCALE } from "@core/theme";
import { Anchor, Stack, Text } from "@mantine/core";
import { projectShiftPath } from "@shared/project-tabs";
import { plainWords } from "@shared/markdown/parse";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { useAgentPlace } from "./agent-place";

/** Who one agent is: its role, its item by number and the shift it works in, which the link opens. */
export const AgentLine = ({ projectId, agent, parentId }: Readonly<{ projectId: string; agent: ShiftDetail; parentId: string }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { who, shift } = useAgentPlace(projectId, agent);
  return (
    <Stack gap={2} data-testid="agent-line">
      <Text fz={scaledText(TYPE_SCALE.figure)} fw={600}>{who}</Text>
      <Anchor component={Link} to={projectShiftPath(projectId, parentId)} size="sm">
        {t("agentPage.shift", { title: shift === undefined ? parentId : plainWords(shift.title) })}
      </Anchor>
    </Stack>
  );
};
