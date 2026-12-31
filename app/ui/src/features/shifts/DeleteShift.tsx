import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { ShiftDeletePreview, ShiftLeaves, ShiftSummary } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { toggled } from "@core/lists";
import { Alert, Button, Checkbox, List, Stack, Text } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useFormat } from "@shared/format";
import { useWhileShown } from "@shared/hooks/use-while-shown";
import { plainWords } from "@shared/markdown/parse";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { Folded } from "@shared/ui/Folded";
import { ListRow, WrappedPath } from "@shared/ui/listed";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { isNameOf, TypedName } from "@shared/ui/TypedName";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { deletePreviewQuery, deleteShift } from "./api";
import { refreshAfterArchiving } from "./ArchiveShift";
import { allowed, canTakeWorktree, deletionOf, holderOf, NOTHING_TICKED, type Ticked } from "./deletion";


/** The catalog action that deletes the shift the window asks about. */
const DELETE_KEY = "shift.delete";

/** How the window changes what is ticked. */
type Ticks = (part: keyof Ticked, name: string, on: boolean) => void;

interface BoxesProps {
  readonly preview: ShiftDeletePreview;
  readonly ticked: Ticked;
  readonly onTick: Ticks;
}

/** What each worktree of the shift would lose, with its boxes: the work that is committed nowhere first, as the folder cannot go before it is given up. */
const Worktrees = ({ preview, ticked, onTick }: BoxesProps) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return preview.worktrees.map((worktree) => {
    const { path, branch, uncommitted } = worktree;
    const free = canTakeWorktree(worktree, ticked);
    return (
      <ListRow key={path} testId="delete-worktree">
        <WrappedPath path={path} />
        {branch !== "" && <Text size="xs" c="dimmed">{t("deleting.onBranch", { branch: leftToRight(branch) })}</Text>}
        {uncommitted.length > 0 && (
          <Stack gap={4} mt={4}>
            <Text size="sm">{t("deleting.uncommitted")}</Text>
            <Folded items={uncommitted}>{(file) => <WrappedPath key={file} path={file} />}</Folded>
            <Checkbox size="sm" color="red" mt={4} label={t("deleting.uncommittedGo")} checked={ticked.uncommitted.includes(path)} onChange={(event) => { onTick("uncommitted", path, event.currentTarget.checked); }} />
          </Stack>
        )}
        <Checkbox size="sm" color="red" mt={4} disabled={!free} label={t("deleting.worktreeGo")} description={free ? undefined : t("deleting.uncommittedFirst")} checked={ticked.worktrees.includes(path)} onChange={(event) => { onTick("worktrees", path, event.currentTarget.checked); }} />
      </ListRow>
    );
  });
};

/** Each branch of the shift with its box: where its work is merged, or how many commits would be lost with it. */
const Branches = ({ preview, ticked, onTick }: BoxesProps) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  return preview.branches.map((branch) => {
    const { name, merged, into, commitsLost } = branch;
    const held = holderOf(branch, preview, ticked) !== undefined;
    const isSafe = merged || commitsLost === 0;
    const kept = merged && into !== null ? t("deleting.merged", { into: leftToRight(into) }) : t("deleting.safe");
    return (
      <ListRow key={name} testId="delete-branch">
        <WrappedPath path={name} />
        <Text size="sm" {...(isSafe ? { c: "dimmed" } : { c: "red", fw: 500 })}>
          {isSafe ? kept : t("deleting.lost", { number: format.number(commitsLost) })}
        </Text>
        <Checkbox size="sm" color="red" mt={4} disabled={held} label={t("deleting.branchGo")} description={held ? t("deleting.worktreeFirst") : undefined} checked={ticked.branches.includes(name)} onChange={(event) => { onTick("branches", name, event.currentTarget.checked); }} />
      </ListRow>
    );
  });
};

/** What of the shift is still open and goes with it, which archiving would carry on instead. */
const OpenWork = ({ leaves }: Readonly<{ leaves: ShiftLeaves }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const open = [
    { kind: "items", number: leaves.items.length },
    { kind: "decisions", number: leaves.decisions.length },
    { kind: "findings", number: leaves.findings },
  ] as const;
  const some = open.filter(({ number }) => number > 0);
  if (some.length === 0) return null;
  return (
    <Alert color="orange" variant="light" data-testid="delete-open">
      <Text size="sm">{t("deleting.open")}</Text>
      <List size="sm" my={4}>
        {some.map(({ kind, number }) => <List.Item key={kind}>{t(`deleting.openKinds.${kind}`, { number: format.number(number) })}</List.Item>)}
      </List>
      <Text size="sm">{t("deleting.archiveInstead")}</Text>
    </Alert>
  );
};

/** What stays after the shift is gone, and where, as the boxes stand now. */
const WhatStays = ({ preview, ticked }: Omit<BoxesProps, "onTick">) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const listed = new Set([...preview.worktrees.map(({ path }) => path), ...preview.branches.map(({ name }) => name)]);
  /** What is never offered, such as the owner's own checkout and the branch it is on. */
  const never = preview.stays.filter(({ kind, path }) => (kind === "worktree" || kind === "branch") && !listed.has(path));
  const folders = [...never.filter(({ kind }) => kind === "worktree").map(({ path }) => path), ...preview.worktrees.map(({ path }) => path).filter((path) => !ticked.worktrees.includes(path))];
  const branches = [...never.filter(({ kind }) => kind === "branch").map(({ path }) => path), ...preview.branches.map(({ name }) => name).filter((name) => !ticked.branches.includes(name))];
  const merged = preview.branches.filter(({ name, merged: isMerged, into }) => isMerged && into !== null && ticked.branches.includes(name));
  if (folders.length + branches.length + merged.length === 0) return null;
  return (
    <Stack gap={4} data-testid="delete-stays">
      <Text size="sm" fw={600}>{t("deleting.stays")}</Text>
      <List size="sm" spacing={2}>
        {folders.map((path) => <List.Item key={`folder-${path}`}>{t("deleting.staysFolder")} <WrappedPath path={path} /></List.Item>)}
        {branches.map((name) => <List.Item key={`branch-${name}`}>{t("deleting.staysBranch")} <WrappedPath path={name} /></List.Item>)}
        {merged.map(({ name, into }) => <List.Item key={`merged-${name}`}>{t("deleting.staysMerged", { branch: leftToRight(name), into: leftToRight(into ?? "") })}</List.Item>)}
      </List>
    </Stack>
  );
};

interface AskProps {
  readonly projectId: string;
  readonly shift: ShiftSummary;
  readonly preview: ShiftDeletePreview;
  readonly onClose: () => void;
  readonly onDeleted: (shift: ShiftSummary) => void;
  /** Reads again what the shift holds, as after a refusal because it changed. */
  readonly onReread: () => void;
}

/** What goes and what stays, the boxes for the work, and the shift's name typed before the button works. */
export const AskToDelete = ({ projectId, shift, preview, onClose, onDeleted, onReread }: AskProps) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tCommon } = useTranslation();
  const queryClient = useQueryClient();
  const { call, busy, error } = useClick();
  const [chosen, setChosen] = useState<Ticked>(NOTHING_TICKED);
  const [typed, setTyped] = useState("");
  const ticked = allowed(preview, chosen);
  const name = plainWords(shift.title);
  const isReady = preview.atWork === null && isNameOf(typed, name);
  const tick: Ticks = (part, each, on) => { setChosen((now) => ({ ...now, [part]: toggled(now[part], each, on) })); };

  useAction(
    () => ({
      descriptor: { key: DELETE_KEY, kind: ACTION_KINDS.destructive, description: "Delete a paused shift for good, with the worktrees and branches the person ticked.", on: { projectId, shiftId: shift.id }, arguments: NO_ARGUMENTS },
      personOnly: true,
      run: async () => {
        try {
          const receipt = await deleteShift(projectId, shift.id, deletionOf(preview, ticked));
          // Told from here and not from the window: what it shows is read again, and gone, as soon as the shift is.
          onDeleted(shift);
          return receipt;
        } catch (cause) {
          onReread();
          throw cause;
        } finally {
          refreshAfterArchiving(queryClient, projectId);
        }
      },
    }),
    [projectId, shift, preview, JSON.stringify(ticked), queryClient, onReread, onDeleted],
  );

  return (
    <form onSubmit={(event) => { event.preventDefault(); if (isReady && busy === null) call(DELETE_KEY, {}); }}>
      <Stack gap="md" data-testid="delete-shift">
        <Text size="sm">{t("deleting.goes")}</Text>
        {preview.atWork !== null && <Alert color="orange" variant="light">{t("deleting.atWork")}</Alert>}
        {shift.leaves !== null && <OpenWork leaves={shift.leaves} />}
        {preview.worktrees.length + preview.branches.length > 0 && (
          <Stack gap="xs" role="group" aria-label={t("deleting.also")}>
            <Text size="sm" fw={600}>{t("deleting.also")}</Text>
            <Text size="xs" c="dimmed">{t("deleting.alsoHint")}</Text>
            <Worktrees preview={preview} ticked={ticked} onTick={tick} />
            <Branches preview={preview} ticked={ticked} onTick={tick} />
          </Stack>
        )}
        <WhatStays preview={preview} ticked={ticked} />
        <DialogFooter
          note={(
            <>
              {/* What turns the button on stays beside it, however long the lists above are. */}
              <Text size="sm" fw={600}>{tCommon("confirm.irreversible")}</Text>
              <TypedName label={t("deleting.confirm", { name })} value={typed} onChange={setTyped} />
              {error !== null && <StateView state={{ kind: "failed", message: error }} />}
            </>
          )}
        >
          <Button variant="default" onClick={onClose}>{tCommon("actions.cancel")}</Button>
          <Button type="submit" color="red" loading={busy !== null} disabled={!isReady}>{t("deleting.label")}</Button>
        </DialogFooter>
      </Stack>
    </form>
  );
};

/** The window's content, once what the shift holds is read. */
const Deletion = ({ projectId, shift, onClose, onDeleted }: Omit<AskProps, "preview" | "onReread">) => {
  const read = useQuery(deletePreviewQuery(projectId, shift.id));
  const { refetch } = read;
  const reread = useCallback(() => { void refetch(); }, [refetch]);
  return (
    <QueryState isPending={read.isPending} error={read.error} hasData={read.data !== undefined} onRetry={reread}>
      {read.data !== undefined && <AskToDelete projectId={projectId} shift={shift} preview={read.data} onClose={onClose} onDeleted={onDeleted} onReread={reread} />}
    </QueryState>
  );
};

/** Deleting a paused shift from a page that shows it: `ask` opens the window about one, `isAsking` says the window is open, and `onDeleted` hears once the shift is gone. */
export const useDeleting = (projectId: string, onDeleted?: (shift: ShiftSummary) => void): { readonly ask: (shift: ShiftSummary) => void; readonly isAsking: boolean; readonly dialog: ReactNode } => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const [asked, setAsked] = useState<ShiftSummary | null>(null);
  const [opened, setOpened] = useState(false);
  const ask = useCallback((shift: ShiftSummary) => { setAsked(shift); setOpened(true); }, []);
  const close = () => { setOpened(false); };
  const deleted = useWhileShown((shift: ShiftSummary) => { close(); onDeleted?.(shift); });
  const dialog = (
    <Dialog opened={opened} onClose={close} title={asked === null ? "" : t("deleting.title", { title: plainWords(asked.title) })} size="lg">
      {asked !== null && <Deletion key={asked.id} projectId={projectId} shift={asked} onClose={close} onDeleted={deleted} />}
    </Dialog>
  );
  return { ask, isAsking: opened, dialog };
};
