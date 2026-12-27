import { ACTION_KINDS } from "@contracts/catalog";
import type { ProjectSummary } from "@contracts/projects";
import type { ProjectRemoval, PurgeRefusal, PurgeResponse, RemovalCounts, RemovalShift, UnsavedWork } from "@contracts/removal";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Alert, Anchor, Button, List, Radio, Stack, Text, TextInput } from "@mantine/core";
import { enumOf, requiredTextArgument, textArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useFormat } from "@shared/format";
import { projectShiftPath } from "@shared/project-tabs";
import { refreshProjects } from "@shared/projects/records";
import { useProjects } from "@shared/projects/use-projects";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { PathText } from "@shared/ui/PathText";
import { StateView } from "@shared/ui/StateView";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { purgeProject, purgeRefusedOf, readRemoval, removalQuery, removeProject } from "./api";
import { takeAnswer } from "@shared/api/take-answer";
import { plainWords } from "@shared/markdown/parse";

/** A project that is off the list now. */
export interface Removed {
  readonly name: string;
  /** The folder of its Nightshift files, when they were deleted with it. */
  readonly deleted: string | null;
}

/** What a person can remove: the project's line on the list, or that and the files Nightshift keeps for it. */
const CHOICES = { list: "list", files: "files" } as const;
type Choice = (typeof CHOICES)[keyof typeof CHOICES];
const isChoice = (value: string): value is Choice => Object.values<string>(CHOICES).includes(value);

/** What the folder holds, in the order it is said. */
const COUNTED = ["shifts", "archived", "plans", "drafts", "decisions", "receipts"] as const satisfies readonly (keyof RemovalCounts)[];

/** Whether what was typed is the project's name; a disk may write an accented letter in two parts, and a keyboard in one. */
const isNameOf = (typed: string, name: string): boolean => typed.trim().normalize() === name.normalize();

/** Folders under a line that says what becomes of them, each whole. */
const Folders = ({ title, paths }: Readonly<{ title: string; paths: readonly string[] }>) => (
  <Stack gap={2}>
    <Text size="sm">{title}</Text>
    {paths.map((path) => (
      <Text key={path} size="xs" ff="monospace" style={{ overflowWrap: "anywhere" }}>
        <bdi dir="ltr">{path}</bdi>
      </Text>
    ))}
  </Stack>
);

/** The work that is nowhere but in the folder, by branch. */
const Unsaved = ({ work }: Readonly<{ work: readonly UnsavedWork[] }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  return (
    <Alert color="red" variant="light" title={t("removal.unsaved")} data-testid="removal-unsaved">
      <Stack gap="xs">
        {work.map(({ branch, path }) => <Folders key={path} title={branch === null ? t("removal.unsavedNoBranch") : t("removal.unsavedOn", { branch: leftToRight(branch) })} paths={[path]} />)}
      </Stack>
    </Alert>
  );
};

/** Everything the person reads before the files go: the folder and what it holds, what would be lost, and what stays. */
const WhatGoes = ({ removal, records }: Readonly<{ removal: ProjectRemoval; records: string }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const counted = (number: number | null) => (number === null ? t("removal.uncounted") : format.number(number));
  return (
    <Stack gap="sm" data-testid="removal-details">
      <Stack gap={4}>
        <Folders title={t("removal.folder")} paths={[records]} />
        <List size="sm">
          {COUNTED.map((kind) => <List.Item key={kind}>{t("removal.count", { kind: t(`removal.counts.${kind}`), number: counted(removal.counts[kind]) })}</List.Item>)}
        </List>
      </Stack>
      {removal.unsaved.length > 0 && <Unsaved work={removal.unsaved} />}
      {removal.shared && <Text size="sm">{t("removal.shared")}</Text>}
      <Text size="sm">{t("removal.stays")}</Text>
      {removal.kept.length > 0 && <Folders title={t("removal.kept")} paths={removal.kept} />}
      <Text size="sm" fw={600}>{tCommon("confirm.irreversible")}</Text>
    </Stack>
  );
};

/** Says what the second choice does, or why it cannot be made. */
const useFilesHint = (): ((removal: ProjectRemoval | null | undefined, failed: boolean) => string) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const format = useFormat();
  return (removal, failed) => {
    if (failed) return t("removal.unread");
    if (removal === undefined) return t("removal.reading");
    if (removal === null) return t("removal.older");
    if (removal.whyNot !== null) return t(`removal.whyNot.${removal.whyNot}`, { projects: format.list(removal.usedBy.map((project) => project.name)) });
    return t(removal.atWork.length > 0 ? "removal.atWork" : "removal.files.hint");
  };
};

/** The shifts to stop first, each leading to its page. */
const AtWork = ({ projectId, shifts }: Readonly<{ projectId: string; shifts: readonly RemovalShift[] }>) => (
  <Stack gap={2} align="flex-start" data-testid="removal-at-work">
    {shifts.map((shift) =>
      // The one shift an early version kept has no page of its own.
      shift.id === "" ? <Text key={shift.title} size="sm"><bdi>{plainWords(shift.title)}</bdi></Text> : <Anchor key={shift.id} component={Link} to={projectShiftPath(projectId, shift.id)} size="sm"><bdi>{plainWords(shift.title)}</bdi></Anchor>,
    )}
  </Stack>
);

/** The files that could not be deleted, and what to do about them. */
const Left = ({ paths }: Readonly<{ paths: readonly string[] }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  return (
    <Alert color="orange" variant="light" role="alert" data-testid="removal-left">
      <Stack gap="xs">
        <Folders title={t("removal.left")} paths={paths} />
        <Text size="sm">{t("removal.leftNext")}</Text>
      </Stack>
    </Alert>
  );
};

interface RemovalProps {
  readonly project: ProjectSummary;
  readonly onClose: () => void;
  readonly onRemoved: (removed: Removed) => void;
}

/** One project's removal: which of the two it is, what goes and what stays, and the project's name typed before its files go. */
const Removal = ({ project, onClose, onRemoved }: RemovalProps) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const { t: tCommon } = useTranslation();
  const queryClient = useQueryClient();
  const { click, busy, error } = useClick();
  const read = useQuery(removalQuery(project.id));
  const removal = read.data;
  const filesHint = useFilesHint();
  const [choice, setChoice] = useState<Choice>(CHOICES.list);
  const [typed, setTyped] = useState("");
  const [refusal, setRefusal] = useState<PurgeRefusal | null>(null);
  const [unfinished, setUnfinished] = useState<PurgeResponse | null>(null);
  const atWork = removal?.atWork ?? [];
  // A deletion that was cut short goes on with the folder it began with.
  const records = unfinished?.deleted ?? removal?.records ?? null;
  const canDelete = records !== null && atWork.length === 0 && !read.isError;
  const withFiles = choice === CHOICES.files;
  const deletes = unfinished === null ? "removal.files.go" : "removal.again";
  const isReady = !withFiles || (canDelete && isNameOf(typed, project.name));

  useAction(
    () => ({
      descriptor: {
        key: "project.purge",
        kind: ACTION_KINDS.destructive,
        description: "Delete every file Nightshift keeps for a project, for good, and take the project off the person's list.",
        arguments: {
          type: "object",
          properties: { projectId: { type: "string", enum: [project.id], description: "The project." }, records: { type: "string", description: "The folder that is deleted, as project.removal names it." } },
          required: ["projectId", "records"],
          additionalProperties: false,
        },
      },
      personOnly: true,
      run: async (args) => {
        setRefusal(null);
        try {
          const answer = await purgeProject({ projectId: project.id, records: requiredTextArgument(args, "records") });
          refreshProjects(queryClient);
          if (answer.left.length > 0) setUnfinished(answer);
          else onRemoved({ name: project.name, deleted: answer.deleted });
          return answer;
        } catch (cause: unknown) {
          const refused = purgeRefusedOf(cause);
          if (refused !== null) {
            setRefusal(refused.why);
            takeAnswer(queryClient, removalQuery(project.id).queryKey, refused.removal);
          }
          throw cause;
        }
      },
    }),
    [project.id, queryClient],
  );

  const remove = async () => {
    if (withFiles) await click("project.purge", { projectId: project.id, records });
    else if (await click("project.remove", { projectId: project.id })) onRemoved({ name: project.name, deleted: null });
  };
  const failure = refusal === null ? error : t(`removal.refused.${refusal}`);
  // Files that are being deleted, or are deleted in part, are past calling off.
  const isPastCancel = busy !== null || unfinished !== null;

  return (
    <form onSubmit={(event) => { event.preventDefault(); if (isReady && busy === null) void remove(); }}>
      <Stack gap="md">
        <PathText path={project.path} size="sm" c="dimmed" />
        <Radio.Group label={t("removal.what")} value={choice} onChange={(value) => { if (isChoice(value)) setChoice(value); }}>
          <Stack gap="xs" mt="xs">
            <Radio value={CHOICES.list} label={t("removal.list.label")} description={t("removal.list.hint")} data-autofocus />
            <Radio value={CHOICES.files} disabled={!canDelete} label={t("removal.files.label")} description={unfinished === null ? filesHint(removal, read.isError) : t("removal.files.hint")} />
          </Stack>
        </Radio.Group>
        {read.isError && (
          <Button variant="subtle" size="compact-sm" style={{ alignSelf: "flex-start" }} loading={read.isFetching} onClick={() => void read.refetch()}>
            {tCommon("actions.retry")}
          </Button>
        )}
        {atWork.length > 0 && <AtWork projectId={project.id} shifts={atWork} />}
        {removal != null && removal.folders.length > 0 && <Folders title={t("removal.folders")} paths={removal.folders} />}
        {withFiles && unfinished === null && removal != null && records !== null && <WhatGoes removal={removal} records={records} />}
        {withFiles && unfinished !== null && <Left paths={unfinished.left} />}
        {withFiles && canDelete && (
          <TextInput label={t("removal.confirm", { name: project.name })} required autoComplete="off" dir="auto" value={typed} onChange={(event) => { setTyped(event.currentTarget.value); }} />
        )}
        <DialogFooter note={failure !== null && <StateView state={{ kind: "failed", message: failure }} />}>
          <Button variant="default" onClick={onClose}>{tCommon(isPastCancel ? "actions.close" : "actions.cancel")}</Button>
          <Button type="submit" color="red" variant={withFiles ? "filled" : "light"} loading={busy !== null} disabled={!isReady}>
            {t(withFiles ? deletes : "removal.list.label")}
          </Button>
        </DialogFooter>
      </Stack>
    </form>
  );
};

/** The dialog that takes a project off the list, with or without the files Nightshift keeps for it; closed while `project` is null. It also lets an agent read what would go, and take a project off the list. */
export const RemoveProjectDialog = ({ project, onClose, onRemoved }: Readonly<Omit<RemovalProps, "project"> & { project: ProjectSummary | null }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const queryClient = useQueryClient();
  const listed = (useProjects().data?.projects ?? []).map((each) => each.id);
  const projectArguments = {
    type: "object",
    properties: { projectId: { type: "string", enum: enumOf(listed), description: "The project." } },
    required: ["projectId"],
    additionalProperties: false,
  } as const;

  useAction(
    () => ({
      descriptor: {
        key: "project.remove",
        kind: ACTION_KINDS.write,
        description: "Take a project off the person's list. Its folder and records stay where they are.",
        arguments: projectArguments,
      },
      isAvailable: () => listed.length > 0,
      run: async (args) => {
        await removeProject(textArgument(args.projectId));
        refreshProjects(queryClient);
      },
    }),
    [listed.join("|"), queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: "project.removal",
        kind: ACTION_KINDS.read,
        description: "Read what deleting a project's Nightshift files would take and what would stay: the folder and what it holds by count, the shifts at work that must stop first, the worktrees and repositories in it whose work is nowhere else, and the folders that are kept. The app's conversations about the project stay as well. It changes nothing; only the person deletes them, with \"Remove project\" in the menu of the project's card on Projects.",
        arguments: projectArguments,
      },
      isAvailable: () => listed.length > 0,
      run: async (args) => {
        const removal = await readRemoval(textArgument(args.projectId));
        if (removal === null) throw new Error("this core does not tell what deleting a project's files takes; update Nightshift");
        return removal;
      },
    }),
    [listed.join("|")],
  );

  return (
    <Dialog opened={project !== null} onClose={onClose} title={project === null ? "" : t("removal.title", { name: project.name })} size="lg">
      {project !== null && <Removal key={project.id} project={project} onClose={onClose} onRemoved={onRemoved} />}
    </Dialog>
  );
};
