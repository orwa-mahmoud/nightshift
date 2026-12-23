import type { ProjectSummary } from "@contracts/projects";
import { leftToRight } from "@core/direction";
import { useMemo } from "react";
import { useProjects } from "./projects/use-projects";
import type { Choice } from "./ui/choices";

type Listed = Pick<ProjectSummary, "id" | "name" | "path">;

/** The folders above a project's own, the nearest last. */
const foldersAbove = ({ path }: Listed): readonly string[] =>
  path
    .split(/[\\/]/)
    .filter((folder) => folder !== "")
    .slice(0, -1);

/** The nearest folders above `project`, as few as tell it from each of `others`. */
const foldersApart = (project: Listed, others: readonly Listed[]): string => {
  const above = foldersAbove(project);
  const rest = others.map(foldersAbove);
  const nearest = (folders: readonly string[], count: number): string => folders.slice(-count).join("/");
  const counts = above.map((_, index) => index + 1);
  const enough = counts.find((count) => rest.every((folders) => nearest(folders, count) !== nearest(above, count)));
  return nearest(above, enough ?? above.length);
};

/** What each project is called on a screen that lists several, by its id: its name, with the folder it is in when another one has the same name. */
export const projectNames = (projects: readonly Listed[]): ReadonlyMap<string, string> =>
  new Map(
    projects.map((project) => {
      const others = projects.filter((other) => other.id !== project.id && other.name === project.name);
      const apart = others.length === 0 ? "" : foldersApart(project, others);
      return [project.id, apart === "" ? project.name : `${project.name} · ${leftToRight(apart)}`] as const;
    }),
  );

/** What every project on the person's list is called, by its id; empty while the list is read. */
export const useProjectNames = (): ReadonlyMap<string, string> => {
  const { data } = useProjects();
  return useMemo(() => projectNames(data?.projects ?? []), [data]);
};

/** The lines of a list to pick one of `projects` from, each by what `names` calls it. */
export const projectChoices = (projects: readonly Pick<ProjectSummary, "id" | "name">[], names: ReadonlyMap<string, string>): Choice[] =>
  projects.map(({ id, name }) => ({ value: id, label: names.get(id) ?? name }));
