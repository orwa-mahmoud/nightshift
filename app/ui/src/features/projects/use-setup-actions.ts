import { ACTION_KINDS } from "@contracts/catalog";
import { SESSION_PURPOSES } from "@contracts/chat";
import type { ProjectSummary, SetupRequest } from "@contracts/projects";
import { SETUP_CHOICES } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { pluginHost, readAgents, useAgents } from "@shared/agents/use-agents";
import { enumOf } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { sendMessage, startSession } from "@shared/chat/api";
import { useChatPanel } from "@shared/chat/panel";
import { refreshProjects } from "@shared/projects/records";
import { recordsOf } from "@shared/projects/use-projects";
import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { setUpProject } from "./api";
import type { Notice } from "./ProjectsNotice";

interface SetupPlace {
  /** The projects on the list not set up yet. */
  readonly waiting: readonly ProjectSummary[];
  /** Says on the page what came of it. */
  readonly say: (notice: Notice) => void;
  /** After a project was set up. */
  readonly onSetUp: (projectId: string) => void;
}

/** The two ways to set Nightshift up in a project on the list: with an agent that asks its questions, and at once with the choices given. */
export const useSetupActions = ({ waiting, say, onSetUp }: SetupPlace): void => {
  const { t } = useTranslation(NAMESPACES.projects);
  const queryClient = useQueryClient();
  const panel = useChatPanel();
  const { agents } = useAgents();
  const setupHost = pluginHost(agents);
  const waitingIds = waiting.map((project) => project.id);
  const waitingFor = (projectId: unknown): ProjectSummary => {
    const project = waiting.find((candidate) => candidate.id === projectId);
    if (project === undefined) throw new Error(`no project ${String(projectId)} is waiting for its setup`);
    return project;
  };

  /** A setup session for a project not set up yet, on an agent that has the plugin, opened in the panel. */
  const setUp = async (project: Pick<ProjectSummary, "id" | "name">) => {
    const host = setupHost ?? pluginHost(await readAgents(queryClient));
    if (host === null) {
      say({ kind: "needsPlugin", name: project.name });
      return { started: false, reason: "no agent has the Nightshift plugin; install it from the agents screen" };
    }
    const session = await startSession({ host, purpose: SESSION_PURPOSES.setup, projectId: project.id });
    await sendMessage(session.id, t("add.setUp", { name: project.name }));
    panel.open({ sessionId: session.id });
    say({ kind: "settingUp", name: project.name });
    return { started: true, sessionId: session.id };
  };

  useAction(
    () => ({
      descriptor: {
        key: "project.setup",
        kind: ACTION_KINDS.write,
        description: "Set Nightshift up in a project on the list that is not set up yet: a setup session opens in the panel and asks the person its questions.",
        arguments: {
          type: "object",
          properties: { projectId: { type: "string", enum: enumOf(waitingIds), description: "The project." } },
          required: ["projectId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => waiting.length > 0,
      run: async (args) => {
        const project = waitingFor(args.projectId);
        return setUp(project);
      },
    }),
    [waitingIds.join("|"), setupHost],
  );

  useAction(
    () => ({
      descriptor: {
        key: "project.setupWithChoices",
        kind: ACTION_KINDS.write,
        description:
          "Set Nightshift up in a project on the list that is not set up yet, at once, by ns setup-project. Every choice left out keeps its shipped value; the answer carries the command's own lines, and done is false when a step refused.",
        arguments: {
          type: "object",
          properties: {
            projectId: { type: "string", enum: enumOf(waitingIds), description: "The project." },
            mode: { type: "string", enum: [...SETUP_CHOICES.mode], description: "How the folder is worked. Left out, the folder decides: a Git repository as one, a folder of notes as artifacts." },
            verificationProfile: { type: "string", enum: [...SETUP_CHOICES.verificationProfile], description: "How often a shift runs the project's checks." },
            execution: { type: "string", enum: [...SETUP_CHOICES.execution], description: "Whether a composed shift starts at once or waits for a review." },
            toolingPolicy: { type: "string", enum: [...SETUP_CHOICES.toolingPolicy], description: "What a shift does about tooling the project does not have." },
            hours: { type: "number", minimum: 1, description: "The hours a composed shift runs. Left out, a shift ends with its list." },
            worktree: { type: "boolean", description: "Each shift works in a Git worktree of its own." },
            autoRemoveMergedWorktrees: { type: "boolean", description: "Whether a Builder's worktree goes by itself once its work is merged and nobody uses it. Left out, it does." },
            recordsFolder: { type: "string", description: "The project's storage location, the folder for its records: a name is a folder in the project, a whole path or one from ~ is anywhere. Left out, it is .nightshift, or the folder already chosen for this project." },
          },
          required: ["projectId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => waiting.length > 0,
      run: async (args) => {
        const project = waitingFor(args.projectId);
        if (args.recordsFolder !== undefined && recordsOf(project) === null) throw new Error("the version of Nightshift behind these screens cannot choose the storage location yet; update it first");
        const request: SetupRequest = { ...args, projectId: project.id };
        const answer = await setUpProject(request);
        refreshProjects(queryClient);
        if (answer.done) {
          say({ kind: "setUpDone", name: project.name });
          onSetUp(project.id);
        }
        return answer;
      },
    }),
    [waitingIds.join("|")],
  );
};
