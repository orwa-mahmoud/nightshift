import type { PlanAgent } from "@contracts/plans";
import type { ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Text } from "@mantine/core";
import { useSteady } from "@shared/hooks/use-steady";
import { type ListAgents, ListInHandProvider } from "@shared/team/context";
import type { EveryPart } from "@shared/team/every-parts";
import { TeamLines } from "@shared/team/TeamLines";
import { useRoleChoices } from "@shared/team/use-role-choices";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useShiftAgents } from "../api";
import { shiftEdited, SHIFT_LIST_ACTIONS } from "../item-changes";
import { teamOf } from "./team-of";

/** The lines of who works a shift, once its agents are read. */
const Lines = ({ projectId, shift, said, agents }: Readonly<{ projectId: string; shift: ShiftDetail; said: ListAgents; agents: readonly PlanAgent[] }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  // The words an agent's fields need, read with the page: asked for later, they would blank it while they load.
  useTranslation(NAMESPACES.characters);
  const [opened, setOpened] = useState<EveryPart | null>(null);
  const { roleChoices } = useRoleChoices(projectId, said, agents);
  const list = shiftEdited(projectId, shift);
  const inHand = useSteady({ projectId, list: list ?? { on: {}, actions: SHIFT_LIST_ACTIONS }, plan: said, agents, choices: roleChoices });
  return (
    <ListInHandProvider value={inHand}>
      {list !== null && <Text size="sm" c="dimmed">{t("whoWorks.hint")}</Text>}
      <TeamLines about={t("whoWorks.title")} coordinatorSays={t("whoWorks.coordinator")} opened={opened} onOpen={setOpened} readOnly={list === null} />
    </ListInHandProvider>
  );
};

/** Who works a shift: its Coordinator, its Builders, and who builds, reviews and takes over the items that name nobody. It changes while the shift runs or is paused. */
export const ShiftTeam = ({ projectId, shift }: Readonly<{ projectId: string; shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const agents = useShiftAgents(projectId, shift.id);
  const team = teamOf(shift);
  if (team === null || shift.planned == null) return null;
  return (
    <Section title={t("whoWorks.title")}>
      <QueryState isPending={agents.isPending} error={agents.error} hasData={agents.data !== undefined} onRetry={() => void agents.refetch()}>
        {agents.data !== undefined && <Lines projectId={projectId} shift={shift} said={{ team, roles: shift.planned.roles, items: [] }} agents={agents.data.agents} />}
      </QueryState>
    </Section>
  );
};
