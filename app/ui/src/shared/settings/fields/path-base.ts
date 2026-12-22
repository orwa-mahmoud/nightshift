import { projectById, useProjects, useRecordsName } from "../../projects/use-projects";
import { groupOf } from "../rule-words";

/** The setting whose folder is inside the project's records folder and named from there. */
const IN_RECORDS = "archive.root";

/** A path that starts at the disk itself, on any system. */
const IN_FULL = /^(?:[/\\]|[A-Za-z]:)/;

/** The records folder in full; its name leads to it from the project's folder, unless it is outside. */
const recordsFolder = (project: string, records: string): string =>
  IN_FULL.test(records) ? records : [project, ...records.split("/")].join(project.includes("\\") ? "\\" : "/");

/** How the paths of one setting are written. */
interface PathBase {
  /** The folder a path starts from; undefined until the projects are read. */
  readonly from: string | undefined;
  /** Whether `~` stands for the person's home, as it does in the paths of a catalog alone. */
  readonly takesHome: boolean;
}

export const usePathBase = (projectId: string, setting: string): PathBase => {
  const project = projectById(useProjects().data, projectId)?.path;
  const records = useRecordsName(projectId);
  const inRecords = project === undefined || records === undefined ? undefined : recordsFolder(project, records);
  return { from: setting === IN_RECORDS ? inRecords : project, takesHome: groupOf(setting) === "catalogs" };
};
