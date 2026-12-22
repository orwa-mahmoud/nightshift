import type { ProjectSummary } from "@contracts/projects";
import { fromHome } from "@core/home";

/** The folders a project's folder is in, the nearest first. */
const foldersAbove = (path: string): readonly string[] => path.split(/[\\/]/).filter((folder) => folder !== "").slice(0, -1).reverse();

/** What tells projects of one name apart, by the project's id: the folders each is in, no more of them than it takes. A name only one project has is not in it. */
export const foldersApart = (projects: readonly ProjectSummary[], home: string | null): ReadonlyMap<string, string> => {
  const apart = new Map<string, string>();
  for (const name of new Set(projects.map((project) => project.name))) {
    const same = projects.filter((project) => project.name === name);
    if (same.length === 1) continue;
    const above = same.map((project) => foldersAbove(fromHome(project.path, home)));
    const most = Math.max(...above.map((folders) => folders.length));
    const nearest = (count: number) => above.map((folders) => folders.slice(0, count).reverse().join("/"));
    let count = 1;
    while (count < most && new Set(nearest(count)).size < same.length) count += 1;
    nearest(count).forEach((folders, index) => {
      const project = same[index];
      if (project !== undefined && folders !== "") apart.set(project.id, folders);
    });
  }
  return apart;
};
