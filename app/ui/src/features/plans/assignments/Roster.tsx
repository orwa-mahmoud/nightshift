import { NAMESPACES } from "@core/constants";
import { Button, Collapse, Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { AssignedAgents } from "./AssignedAgents";
import { AssignmentSummary } from "@shared/team/AssignmentRow";
import classes from "@shared/team/assignments.module.css";
import { usePlanInHand } from "./context";
import { ownLine, saidAt } from "@shared/team/lines";
import { useAgentWords } from "@shared/team/use-words";

/** Who will work the shift, counted by role, and on demand each agent with the model, character and skills it starts with. */
export const Roster = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan, agents = [] } = usePlanInHand();
  const words = useAgentWords(projectId);
  const format = useFormat();
  const [opened, setOpened] = useState(false);
  return (
    <Stack gap="xs" data-testid="roster">
      <Group justify="space-between" wrap="nowrap" align="flex-start" gap="sm">
        <AssignedAgents assigned={plan.assigned} />
        {agents.length > 0 && (
          <Button size="compact-xs" variant="subtle" style={{ flex: "none" }} aria-expanded={opened} onClick={() => { setOpened(!opened); }}>
            {t(opened ? "agents.hide" : "agents.show")}
          </Button>
        )}
      </Group>
      <Collapse expanded={opened}>
        <Stack gap={6} component="ul" m={0} p={0} style={{ listStyle: "none" }}>
          {agents.map((agent) => {
            const line = ownLine(agent);
            return (
              <li key={JSON.stringify(line)} className={classes.listed} data-testid="roster-agent">
                <Text size="xs" c="dimmed">
                  {agent.item === null ? words.role(line) : t("agents.onItem", { role: words.role(line), item: agent.item })}
                  {agent.count > 1 ? ` × ${format.number(agent.count)}` : ""}
                </Text>
                <AssignmentSummary line={line} said={saidAt(plan, line)} />
              </li>
            );
          })}
        </Stack>
      </Collapse>
    </Stack>
  );
};
