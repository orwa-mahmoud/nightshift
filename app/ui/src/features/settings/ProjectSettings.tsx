import { NAMESPACES } from "@core/constants";
import { Select } from "@mantine/core";
import { useAddressParams } from "@shared/hooks/use-address-params";
import { SETTINGS_PROJECT_PARAM } from "@shared/more-pages";
import { projectChoices, useProjectNames } from "@shared/project-names";
import { readyProjects, useProjects } from "@shared/projects/use-projects";
import { RuleSettings } from "@shared/settings/RuleSettings";
import { PROJECT_SETTINGS } from "@shared/settings/rules";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { NoProjects } from "./NoProjects";
import { SettingSearch, useFound } from "./search";

/**
 * The settings a project's shifts start from, for the project picked: the same screen the project's
 * own page has, searched by the field at the top of the page.
 */
export const ProjectSettings = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const projects = useProjects();
  const names = useProjectNames();
  const listed = readyProjects(projects.data);
  // In the address, so it stays picked while another group is looked at and when the page is loaded again.
  const [params, setParams] = useAddressParams();
  const chosen = params.get(SETTINGS_PROJECT_PARAM);
  const choose = (id: string | null) => {
    setParams((now) => {
      if (id !== null) now.set(SETTINGS_PROJECT_PARAM, id);
      return now;
    }, { replace: true });
  };
  const projectId = listed.some((project) => project.id === chosen) ? chosen : (listed[0]?.id ?? null);
  const search = useContext(SettingSearch);
  const named = useFound(t("project.title"), t("project.pick"), t("groups.shifts.about"));
  return (
    <Section title={t("project.title")}>
      {projectId === null ? (
        <div data-setting={named || undefined}>
          <QueryState isPending={projects.isPending} error={projects.error} hasData={projects.data !== undefined} onRetry={() => void projects.refetch()}>
            <NoProjects />
          </QueryState>
        </div>
      ) : (
        <>
          <div data-setting={named || undefined}>
            <Select label={t("project.pick")} value={projectId} onChange={choose} allowDeselect={false} data={projectChoices(listed, names)} w={320} maw="100%" mb="md" />
          </div>
          <RuleSettings key={projectId} projectId={projectId} place={PROJECT_SETTINGS} search={search} />
        </>
      )}
    </Section>
  );
};
