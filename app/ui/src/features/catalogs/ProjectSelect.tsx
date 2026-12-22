import { Select } from "@mantine/core";
import { readyProjects, useProjects } from "@shared/projects/use-projects";
import { useState } from "react";
import type { CatalogPlace } from "@shared/catalogs/scopes";

/** The ready project something from the catalogs goes to: the page's own, or the one chosen; null when there is none. */
export const useChosenProject = (place: CatalogPlace) => {
  const projects = useProjects();
  const [chosen, setChosen] = useState<string | null>(place);
  const ready = readyProjects(projects.data);
  return { ready, projectId: chosen ?? ready[0]?.id ?? null, choose: setChosen };
};

/** Asks which project, among the ready ones. */
export const ProjectSelect = ({ label, chosen: { ready, projectId, choose } }: Readonly<{ label: string; chosen: ReturnType<typeof useChosenProject> }>) => (
  <Select label={label} value={projectId} onChange={choose} data={ready.map((project) => ({ value: project.id, label: project.name }))} allowDeselect={false} searchable />
);
