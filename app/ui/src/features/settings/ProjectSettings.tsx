import { AGENT_ROLES, SHIFT_STATES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Select, Stack, Text } from "@mantine/core";
import { useProjectShifts } from "@shared/decisions/ask-owner";
import { useProjects } from "@shared/projects/use-projects";
import { Section } from "@shared/ui/Section";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { SettingRow } from "./SettingRow";

interface ProjectSettingsProps {
  readonly title: string;
  /** What to read when there is no project to choose a setting for. */
  readonly noProject: string;
  /** The rows of one project, or of one of its shifts when `shiftId` names it. */
  readonly children: (projectId: string, shiftId: string | null) => ReactNode;
}

/** Settings a project keeps in its rules file, shown for it and for each of its shifts that is not filed. */
export const ProjectSettings = ({ title, noProject, children }: ProjectSettingsProps) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const projects = useProjects();
  const listed = projects.data?.projects ?? [];
  const [chosen, setChosen] = useState<string | null>(null);
  const projectId = chosen !== null && listed.some((project) => project.id === chosen) ? chosen : (listed[0]?.id ?? "");
  const shifts = useProjectShifts(projectId === "" ? null : projectId);
  const live = (shifts.data?.shifts ?? []).filter((shift) => shift.role === AGENT_ROLES.coordinator && shift.archive === null && shift.state !== SHIFT_STATES.ended);

  return (
    <Section title={title}>
      {listed.length === 0 ? (
        <Text size="sm" c="dimmed">
          {noProject}
        </Text>
      ) : (
        <Stack gap="md">
          <SettingRow label={t("askOwner.project.label")} hint={t("askOwner.project.hint")} heads>
            {(labelId) => (
              <Select aria-labelledby={labelId} value={projectId} onChange={setChosen} allowDeselect={false} data={listed.map((project) => ({ value: project.id, label: project.name }))} />
            )}
          </SettingRow>
          <div key={projectId}>{children(projectId, null)}</div>
          {live.map((shift) => (
            <Stack key={shift.id} gap={4}>
              <Text size="sm" fw={600}>
                {t("askOwner.shift", { name: shift.title === "" ? shift.id : shift.title })}
              </Text>
              {children(projectId, shift.id)}
            </Stack>
          ))}
        </Stack>
      )}
    </Section>
  );
};
