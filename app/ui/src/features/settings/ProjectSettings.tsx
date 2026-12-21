import { NAMESPACES } from "@core/constants";
import { Select, Text } from "@mantine/core";
import { useProjects } from "@shared/projects/use-projects";
import { RuleSettings } from "@shared/settings/RuleSettings";
import { Section } from "@shared/ui/Section";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useFound } from "./search";

/** The settings a project's shifts start from, for the project picked: the same screen the project's own page has. */
export const ProjectSettings = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const listed = useProjects().data?.projects ?? [];
  const [chosen, setChosen] = useState<string | null>(null);
  const projectId = listed.some((project) => project.id === chosen) ? chosen : (listed[0]?.id ?? null);
  if (!useFound(t("project.title"), t("project.pick"), t("groups.shifts.about"))) return null;
  return (
    <Section title={t("project.title")}>
      <div data-setting>
        {projectId === null ? (
          <Text size="sm" c="dimmed">
            {t("project.none")}
          </Text>
        ) : (
          <>
            <Select label={t("project.pick")} value={projectId} onChange={setChosen} allowDeselect={false} data={listed.map((project) => ({ value: project.id, label: project.name }))} w={320} maw="100%" mb="md" />
            <RuleSettings key={projectId} projectId={projectId} place={{ kind: "project" }} />
          </>
        )}
      </div>
    </Section>
  );
};
