import { FOLLOW_CATEGORY, type SharingChangeAnswer, type SharingSetChoice } from "@contracts/sharing";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { QUERY_KEYS } from "@core/constants";
import { useAction } from "@shared/catalog/context";
import { projectById, useProjects, useRecordsName } from "@shared/projects/use-projects";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { acceptPulled, changeSharing, cleanRecords, readSharing, useSharing } from "./api";
import { pathInProject } from "./clean";
import { cleanable } from "./NamingList";
import { type Where } from "./parts";
import { PATH_CHOICES, pathsArgument, sharingSetArgument, type SharingSetting, targetsOf, withChoice } from "./sharing-choices";
import { useClick } from "@shared/catalog/use-click";
import { projectArguments } from "./health";
import { projectIdField } from "@shared/catalog/arguments";

const READ_KEY = "sharing.read";
const PREVIEW_KEY = "sharing.preview";
const APPLY_KEY = "sharing.apply";
const ACCEPT_KEY = "sharing.accept";
const CLEAN_KEY = "sharing.clean";

/**
 * The project's sharing and every change of it a person can make: choices drafted, previewed and
 * applied, records cleaned of what names the computer, and pulled instructions accepted.
 */
export const useSharingChanges = (projectId: string) => {
  const queryClient = useQueryClient();
  const projects = useProjects();
  const sharing = useSharing(projectId);
  const { click, busy, error } = useClick();
  // Each says beside its own list why it did not run.
  const cleaning = useClick();
  const accepting = useClick();
  const [draft, setDraft] = useState<readonly SharingSetting[]>([]);
  const [preview, setPreview] = useState<{ set: readonly SharingSetting[]; answer: SharingChangeAnswer } | null>(null);
  const [applied, setApplied] = useState<SharingChangeAnswer | null>(null);
  const [accepted, setAccepted] = useState(false);
  const [cleaned, setCleaned] = useState(false);
  const listed = projectById(projects.data, projectId);
  const projectPath = listed?.path ?? null;
  const records = useRecordsName(projectId);
  const ignoreFile = records === undefined ? "the storage location's .gitignore" : `${records}/.gitignore`;
  const where: Where = (path) => pathInProject(projectPath, path);
  const state = sharing.data;
  const targets = state === undefined ? [] : targetsOf(state);
  const pulledPaths = (state?.pulled ?? []).map((one) => one.path);
  // A previewed change also says which of the records it would share name the computer, so they can be cleaned first.
  const naming = preview?.answer.naming ?? state?.naming ?? [];
  const cleanPaths = cleanable(naming);

  const project = projectIdField(projectId);
  const setSchema = {
    type: "array",
    minItems: 1,
    items: {
      type: "object",
      properties: { target: { type: "string", enum: targets, description: "A category or one of its paths." }, choice: { type: "string", enum: PATH_CHOICES, description: `${FOLLOW_CATEGORY} makes a path follow its category again; a category takes shared or personal.` } },
      required: ["target", "choice"],
      additionalProperties: false,
    },
  };
  const changeSchema = { type: "object", properties: { projectId: project, set: setSchema }, required: ["projectId", "set"], additionalProperties: false };
  const refresh = () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.sharing(projectId) });

  useAction(
    () => ({
      descriptor: {
        key: READ_KEY,
        kind: ACTION_KINDS.read,
        description: "Read the project's sharing: each category and path, shared or personal, what Git holds for it, links others cannot follow, sensitive paths that would be shared, shared records that name this computer by a path or a conversation's id, and pulled changes awaiting acceptance.",
        projectArgument: "projectId",
        arguments: projectArguments(projectId),
      },
      run: () => queryClient.query({ queryKey: QUERY_KEYS.sharing(projectId), queryFn: () => readSharing(projectId) }),
    }),
    [projectId, queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: PREVIEW_KEY,
        kind: ACTION_KINDS.read,
        description: "Preview a change of sharing by category or path: Nightshift's ignore block before and after, what it newly shares or keeps personal, tracked paths Git keeps in history, sensitive paths, and the records it would share that name this computer. Changes nothing.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: changeSchema,
      },
      run: async (args) => {
        if (state === undefined) throw new Error("the project's sharing has not been read yet");
        const set = sharingSetArgument(args.set, state);
        const answer = await changeSharing(projectId, { set, apply: false });
        setApplied(null);
        setPreview({ set, answer });
        return answer;
      },
    }),
    [projectId, targets.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: APPLY_KEY,
        kind: ACTION_KINDS.write,
        description: `Apply a change of sharing: rewrites only Nightshift's own block of ${ignoreFile}, keeps the person's lines, stages nothing, and answers the tracked files the index now holds unexpectedly.`,
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: changeSchema,
      },
      personOnly: true,
      run: async (args) => {
        if (state === undefined) throw new Error("the project's sharing has not been read yet");
        const answer = await changeSharing(projectId, { set: sharingSetArgument(args.set, state), apply: true });
        setPreview(null);
        setDraft([]);
        setApplied(answer);
        await refresh();
        return answer;
      },
    }),
    [projectId, targets.join("|"), ignoreFile, queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: ACCEPT_KEY,
        kind: ACTION_KINDS.write,
        description: "Accept pulled shared rules, plans or catalogs that changed since the person last accepted them, so they bind from now on.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { projectId: project, paths: { type: "array", minItems: 1, items: { type: "string", enum: pulledPaths } } },
          required: ["projectId", "paths"],
          additionalProperties: false,
        },
      },
      personOnly: true,
      isAvailable: () => pulledPaths.length > 0,
      run: async (args) => {
        const answer = await acceptPulled(projectId, { paths: pathsArgument(args.paths, pulledPaths) });
        setAccepted(true);
        await refresh();
        return answer;
      },
    }),
    [projectId, pulledPaths.join("|"), queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: CLEAN_KEY,
        kind: ACTION_KINDS.write,
        description: "Write the records named without what names this computer: its paths from the project or from ~, and each conversation by a label that still opens it for the person. Only a record the sharing or its preview lists can be named.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { projectId: project, paths: { type: "array", minItems: 1, items: { type: "string" } } },
          required: ["projectId", "paths"],
          additionalProperties: false,
        },
      },
      personOnly: true,
      isAvailable: () => cleanPaths.length > 0,
      run: async (args) => {
        const answer = await cleanRecords(projectId, { paths: pathsArgument(args.paths, cleanPaths) });
        setCleaned(true);
        if (preview !== null) setPreview({ set: preview.set, answer: await changeSharing(projectId, { set: preview.set, apply: false }) });
        await refresh();
        return answer;
      },
    }),
    [projectId, cleanPaths.join("|"), preview, queryClient],
  );

  const choose = (target: string, choice: SharingSetChoice) => {
    if (state === undefined) return;
    setDraft((before) => withChoice(state, before, target, choice));
    setPreview(null);
    setApplied(null);
  };

  const discard = () => { setDraft([]); setPreview(null); };
  return {
    sharing,
    where,
    naming,
    draft,
    choose,
    discard,
    preview,
    applied,
    accepted,
    cleaned,
    /** What the change of sharing is doing, and why it did not run. */
    change: { previewing: busy === PREVIEW_KEY, applying: busy === APPLY_KEY, isBusy: busy !== null, error },
    cleaning: { isBusy: cleaning.busy !== null, error: cleaning.error },
    accepting: { isBusy: accepting.busy !== null, error: accepting.error },
    showChange: () => void click(PREVIEW_KEY, { projectId, set: draft }),
    applyChange: (set: readonly SharingSetting[]) => void click(APPLY_KEY, { projectId, set }),
    clean: (paths: readonly string[]) => { setCleaned(false); void cleaning.click(CLEAN_KEY, { projectId, paths }); },
    accept: (paths: readonly string[]) => { setAccepted(false); void accepting.click(ACCEPT_KEY, { projectId, paths }); },
  };
};
