import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { RetentionApplied, RetentionCandidate, RetentionPreview } from "@contracts/health";
import type { DeliverySummary } from "@contracts/history";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Button, Group, List, ScrollArea, Stack, Text } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useProjectShifts } from "@shared/decisions/ask-owner";
import { InlineText } from "@shared/markdown/InlineText";
import { useLeftReason } from "@shared/records/left-reason";
import { Dialog } from "@shared/ui/Dialog";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { applyRetentionAsk, folderOfPath, useLogs, useOriginals } from "./retention";

/** What a card can delete of one filed shift. */
export const DELETE_KINDS = { records: "records", logs: "logs" } as const;
export type DeleteKind = (typeof DELETE_KINDS)[keyof typeof DELETE_KINDS];

const DELETE_KEYS = { records: "history.delete-originals", logs: "history.delete-logs" } as const;
/** How tall the list of files grows before it scrolls. */
const FILES_HEIGHT = 320;

/** A file as it is named below the archive, the way its shift's folder is. */
const below = (candidate: RetentionCandidate, file: string): string => {
  const folder = folderOfPath(candidate.path) ?? candidate.path;
  const at = file.split(/[\\/]/).lastIndexOf(folder);
  return at >= 0 ? file.split(/[\\/]/).slice(at).join("/") : file;
};

/** The exact files that go, and whether Git can bring them back. */
const Files = ({ going, kind }: Readonly<{ going: readonly RetentionCandidate[]; kind: DeleteKind }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  return (
    <Stack gap="xs">
      <Text size="sm">{kind === DELETE_KINDS.records ? t("originals.confirmAbout") : t("logs.confirmAbout")}</Text>
      <Text size="sm" c={going.some((one) => one.tracked) ? "dimmed" : "red"}>
        {going.some((one) => one.tracked) ? t("originals.tracked") : t("originals.untracked")}
      </Text>
      <ScrollArea.Autosize mah={FILES_HEIGHT}>
        <Stack gap={2} data-testid="originals-files">
          {going.flatMap((one) => one.contents.map((file) => <PathText key={file} path={below(one, file)} size="xs" />))}
        </Stack>
      </ScrollArea.Autosize>
    </Stack>
  );
};

/** Why nothing can be deleted now: the shift that runs, by its title where the project still lists it. */
const RunningShift = ({ projectId, shiftId }: Readonly<{ projectId: string; shiftId: string }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const title = useProjectShifts(projectId).data?.shifts.find((shift) => shift.id === shiftId)?.title;
  return (
    <Alert color="orange" variant="light">
      {title === undefined ? t("originals.armedUnnamed") : t("originals.armed", { shift: title })}
    </Alert>
  );
};

/** What a deletion did: each path that went, and each left with why. */
const Outcome = ({ applied }: Readonly<{ applied: RetentionApplied }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const reasonOf = useLeftReason();
  const left = [...applied.skipped, ...applied.failed.map(({ path, error, words }) => ({ path, reason: error, words }))];
  const nameOf = (path: string) => folderOfPath(path) ?? path;
  return (
    <Alert color={left.length === 0 ? "teal" : "orange"} variant="light" role="status" data-testid="originals-outcome">
      {applied.removed.length > 0 && <Text size="sm">{t("originals.removed")}</Text>}
      <List size="sm">{applied.removed.map(({ path }) => <List.Item key={path}><bdi>{nameOf(path)}</bdi></List.Item>)}</List>
      {left.length > 0 && <Text size="sm">{t("originals.skipped")}</Text>}
      <List size="sm">
        {left.map(({ path, reason, words }) => (
          <List.Item key={path}>
            <bdi>{nameOf(path)}</bdi>
            <Text size="xs" c="dimmed" dir="auto" style={{ overflowWrap: "anywhere" }}>
              {reasonOf(words, reason)}
            </Text>
          </List.Item>
        ))}
      </List>
    </Alert>
  );
};

/** Why this shift's records stay, when the preview keeps them. */
const Kept = ({ preview, folder, summary }: Readonly<{ preview: RetentionPreview; folder: string; summary: DeliverySummary | null }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const { t: tHealth } = useTranslation(NAMESPACES.health);
  const reasonOf = useLeftReason();
  const ofFolder = ({ path }: { readonly path: string }) => folderOfPath(path) === folder;
  const kept = preview.protected.find(ofFolder);
  if (summary !== null && summary.missing.length > 0) {
    return (
      <Stack gap={2} data-testid="original-kept">
        <Text size="sm" c="orange">{t("originals.kept")}</Text>
        {summary.missing.map((item) => (
          <Text key={item} size="sm" c="dimmed"><InlineText text={item} /></Text>
        ))}
      </Stack>
    );
  }
  return (
    <Stack gap={2} data-testid="original-kept">
      <Text size="sm" c="orange">{t("originals.keptWhy")}</Text>
      <Text size="sm" c="dimmed">
        {kept === undefined ? t("originals.noRecords") : tHealth(`retention.why.${kept.why}`)}
      </Text>
      {kept !== undefined && kept.detail !== "" && (
        <Text size="xs" c="dimmed" dir="auto" style={{ overflowWrap: "anywhere" }}>
          {reasonOf(kept.words, kept.detail)}
        </Text>
      )}
    </Stack>
  );
};

/**
 * Deleting one filed shift's original records, or its logs. The person sees every file that would go,
 * and only their yes to that list deletes it. A summary that leaves out a completed item offers no
 * records delete; logs never take a written record or evidence.
 */
export const DeleteFiled = ({ projectId, folder, title, kind, summary, opened, onClose }: Readonly<{
  projectId: string;
  folder: string;
  title: string;
  kind: DeleteKind;
  summary: DeliverySummary | null;
  opened: boolean;
  onClose: () => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const { t: tCommon } = useTranslation();
  const queryClient = useQueryClient();
  const { call, busy, error } = useClick();
  const [applied, setApplied] = useState<RetentionApplied | null>(null);
  const records = kind === DELETE_KINDS.records;
  const originals = useOriginals(projectId, opened && records, folder);
  const logs = useLogs(projectId, opened && !records, folder);
  const preview = records ? originals : logs;
  const candidates = preview.data?.candidates ?? [];
  const armed = preview.data?.armed ?? null;
  const paths = candidates.map(({ path }) => path);
  const key = DELETE_KEYS[kind];
  useAction(
    () => ({
      descriptor: {
        key,
        kind: ACTION_KINDS.destructive,
        description: records
          ? "Delete the original records of the named filed shift, whose delivery summary covers every item it completed, as the open dialog lists them. Each is checked again first; one that changed is left."
          : "Delete the runtime logs of the named filed shift, as the open dialog lists them. Receipts, decisions, the punch list, pages and evidence stay. Each is checked again first; one that changed is left.",
        on: { projectId },
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: { paths: { type: "array", minItems: 1, items: { type: "string", enum: paths }, description: "The paths the person confirmed." }, folder: { type: "string", description: "The shift's archive folder." } }, required: ["paths", "folder"], additionalProperties: false },
      },
      isAvailable: () => opened && paths.length > 0 && armed === null,
      run: async (args) => {
        if (args.folder !== folder) throw new Error(`folder is ${folder}`);
        const named = Array.isArray(args.paths) ? args.paths : [];
        const approved = candidates.filter(({ path }) => named.includes(path)).map(({ path, fingerprint }) => ({ path, fingerprint }));
        const answer = await applyRetentionAsk(projectId, records ? { condensed: true, shift: folder, approved } : { logs: true, shift: folder, approved });
        setApplied(answer);
        await Promise.all([QUERY_KEYS.history(projectId), QUERY_KEYS.shifts(projectId), QUERY_KEYS.projectHealth(projectId), QUERY_KEYS.originals(projectId), QUERY_KEYS.logs(projectId)].map((queryKey) => queryClient.invalidateQueries({ queryKey })));
        return answer;
      },
    }),
    [projectId, folder, opened, candidates.map(({ path, fingerprint }) => `${path} ${fingerprint}`).join("|"), armed, queryClient, records, key],
  );
  const leave = tCommon(applied === null ? "actions.cancel" : "actions.close");
  const close = () => {
    setApplied(null);
    onClose();
  };
  const ready = candidates.length > 0 && (!records || summary === null || summary.missing.length === 0);
  return (
    <Dialog opened={opened} onClose={close} title={records ? t("originals.title") : t("logs.title")} size="lg">
      <Stack gap="md" data-testid={records ? "delete-originals" : "delete-logs"} onClick={(event) => { event.stopPropagation(); }}>
        <Text size="sm">{records ? t("originals.aboutOne", { shift: title }) : t("logs.about", { shift: title })}</Text>
        {applied !== null && <Outcome applied={applied} />}
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
        <QueryState isPending={preview.isPending} error={preview.error} hasData={preview.data !== undefined} onRetry={() => void preview.refetch()}>
          {preview.data !== undefined && (
            <>
              {armed !== null && <RunningShift projectId={projectId} shiftId={armed} />}
              {ready ? <Files going={candidates} kind={kind} /> : <Kept preview={preview.data} folder={folder} summary={summary} />}
            </>
          )}
        </QueryState>
        <Group justify="flex-end" gap="xs">
          <Button variant="default" onClick={close}>{leave}</Button>
          {applied === null && (
            <Button color="red" loading={busy !== null} disabled={!ready || armed !== null} onClick={() => { call(key, { paths, folder }); }}>
              {t("originals.confirm")}
            </Button>
          )}
        </Group>
      </Stack>
    </Dialog>
  );
};
