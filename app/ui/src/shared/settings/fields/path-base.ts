import type { ProjectSummary } from "@contracts/projects";
import { projectById, useProjects } from "../../projects/use-projects";
import { groupOf } from "../rule-words";

/** The setting whose folder is inside the project's records folder and named from there. */
const IN_RECORDS = "archive.root";

/** A path that starts at the disk itself, on any system. */
const IN_FULL = /^(?:[/\\]|[A-Za-z]:)/;

const recordsFolder = ({ path, records }: ProjectSummary): string => {
  if (IN_FULL.test(records)) return records;
  return [path, ...records.split("/")].join(path.includes("\\") ? "\\" : "/");
};

/** How the paths of one setting are written. */
interface PathBase {
  /** The folder a path starts from; undefined until the projects are read. */
  readonly from: string | undefined;
  /** Whether `~` stands for the person's home, as it does in the paths of a catalog alone. */
  readonly takesHome: boolean;
}

export const usePathBase = (projectId: string, setting: string): PathBase => {
  const project = projectById(useProjects().data, projectId);
  const from = project !== undefined && setting === IN_RECORDS ? recordsFolder(project) : project?.path;
  return { from, takesHome: groupOf(setting) === "catalogs" };
};
