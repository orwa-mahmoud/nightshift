import type { RecordsWay } from "@contracts/projects";
import { ACTION_KINDS } from "@contracts/catalog";
import { RECORDS_WAYS } from "@contracts/projects";
import { enumOf, requiredTextArgument, textArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useQueryClient } from "@tanstack/react-query";
import { createContext, type ReactNode, useCallback, useContext, useState } from "react";
import { acceptLink, changeRecords, previewRecords, type RecordsChange, type RecordsStart, refreshRecords } from "./records";
import { RecordsFolderDialog } from "./RecordsFolderDialog";
import { projectById, projectsQuery, recordsOf, useProjects } from "./use-projects";

const WAYS: readonly RecordsWay[] = Object.values(RECORDS_WAYS);
const isWay = (value: unknown): value is RecordsWay => (WAYS as readonly unknown[]).includes(value);

type OpenRecords = (projectId: string, start?: RecordsStart) => void;

const RecordsFolderContext = createContext<OpenRecords | null>(null);

/** Opens the dialog of a project's records folder; null outside a page that has it. */
export const useRecordsFolder = (): OpenRecords | null => useContext(RecordsFolderContext);

const changeOf = (args: Readonly<Record<string, unknown>>): RecordsChange => {
  if (!isWay(args.way)) throw new Error(`way must be one of ${WAYS.join(", ")}`);
  return { way: args.way, folder: requiredTextArgument(args, "folder"), ...(args.shareLink === true ? { shareLink: true } : {}) };
};

/** What a page needs for its projects' records folders: the dialog that says which is in use and changes it, and the same for an agent. */
export const RecordsFolder = ({ children }: Readonly<{ children: ReactNode }>) => {
  const projects = useProjects();
  const queryClient = useQueryClient();
  const [opened, setOpened] = useState<{ readonly projectId: string; readonly start: RecordsStart | undefined } | null>(null);
  const open = useCallback<OpenRecords>((projectId, start) => { setOpened({ projectId, start }); }, []);
  const project = opened === null ? undefined : projectById(projects.data, opened.projectId);
  const told = (projects.data?.projects ?? []).filter((listed) => recordsOf(listed) !== null).map((listed) => listed.id);
  const projectId = { type: "string", enum: enumOf(told), description: "The project." } as const;
  const ways = "move takes the whole folder to a new name or place, fresh sets up a new empty folder and leaves the old one untouched, use goes on with a folder that already holds records.";
  const change = {
    way: { type: "string", enum: [...WAYS], description: ways },
    folder: { type: "string", description: "The folder: a name is a folder in the project, a whole path or one from ~ is anywhere." },
    shareLink: { type: "boolean", description: "Write the project's .nightshift-link for everyone who gets the project through Git; the person commits it. Left out, the change is only for this computer." },
  } as const;

  useAction(
    () => ({
      descriptor: {
        key: "project.records",
        kind: ACTION_KINDS.read,
        description: "Read where a project keeps its Nightshift records: the folder, what chose it (the person's list, the project's link or the default), the other folder when the list and the link differ, the folders it used before, and what is wrong when the folder cannot be used. With a way and a folder it also says what that change would do, and changes nothing.",
        arguments: { type: "object", properties: { projectId, ...change }, required: ["projectId"], additionalProperties: false },
      },
      isAvailable: () => told.length > 0,
      run: async (args) => {
        const asked = projectById(await queryClient.query({ ...projectsQuery, staleTime: 0 }), textArgument(args.projectId));
        if (asked === undefined) throw new Error(`no project has the id ${textArgument(args.projectId)}`);
        const { state, records } = asked;
        return args.way === undefined ? { state, records } : { state, records, preview: await previewRecords(asked.id, changeOf(args)) };
      },
    }),
    [told.join("|"), queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: "project.records.change",
        kind: ACTION_KINDS.destructive,
        description: `Change the folder a project keeps its Nightshift records in: ${ways} Read project.records with the same way and folder first: it says what changes and what stands in the way, such as a shift at work.`,
        arguments: { type: "object", properties: { projectId, ...change }, required: ["projectId", "way", "folder"], additionalProperties: false },
      },
      isAvailable: () => told.length > 0,
      run: async (args) => {
        const answer = await changeRecords(textArgument(args.projectId), changeOf(args));
        refreshRecords(queryClient);
        return answer;
      },
    }),
    [told.join("|"), queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: "project.records.accept",
        kind: ACTION_KINDS.write,
        description: "Accept a project's own link, which came through Git and leads to a records folder outside the project, so that folder is used from now on.",
        arguments: {
          type: "object",
          properties: { projectId, folder: { type: "string", description: "The folder the link leads to, as the project's records name it." } },
          required: ["projectId", "folder"],
          additionalProperties: false,
        },
      },
      personOnly: true,
      isAvailable: () => told.length > 0,
      run: async (args) => {
        const answer = await acceptLink({ projectId: textArgument(args.projectId), folder: requiredTextArgument(args, "folder") });
        refreshRecords(queryClient);
        return answer;
      },
    }),
    [told.join("|"), queryClient],
  );

  return (
    <RecordsFolderContext.Provider value={open}>
      {children}
      <RecordsFolderDialog project={project} start={opened?.start} onClose={() => { setOpened(null); }} />
    </RecordsFolderContext.Provider>
  );
};
