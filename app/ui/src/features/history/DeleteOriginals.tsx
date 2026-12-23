import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { RetentionApplied, RetentionCandidate, RetentionPreview } from "@contracts/health";
import type { DeliverySummary } from "@contracts/history";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Button, Checkbox, Group, List, ScrollArea, Stack, Text } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useProjectShifts } from "@shared/decisions/ask-owner";
import { InlineText } from "@shared/markdown/InlineText";
import { useLeftReason } from "@shared/records/left-reason";
import { Dialog } from "@shared/ui/Dialog";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { IconTrash } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { deleteOriginals, useOriginals } from "./api";

const DELETE_KEY = "history.delete-originals";
/** How tall the list of files grows before it scrolls. */
const FILES_HEIGHT = 320;

const folderOf = (path: string): string => path.split(/[\\/]/).at(-1) ?? path;
/** A file as it is named below the archive, the way its shift's folder is. */
const below = (candidate: RetentionCandidate, file: string): string => `${folderOf(candidate.path)}${file.slice(candidate.path.length)}`;

/** One summarized shift: ready to choose once its summary was checked, else what keeps its records. */
const Original = ({ summary, preview, chosen, onChoose }: Readonly<{ summary: DeliverySummary; preview: RetentionPreview; chosen: readonly string[]; onChoose: (path: string, on: boolean) => void }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const { t: tHealth } = useTranslation(NAMESPACES.health);
  const reasonOf = useLeftReason();
  const ofFolder = ({ path }: { readonly path: string }) => folderOf(path) === summary.folder;
  const candidate = preview.candidates.find(ofFolder);
  const title = <InlineText text={summary.title === "" ? summary.folder : summary.title} />;
  if (candidate !== undefined && summary.missing.length === 0) {
    return <Checkbox label={title} description={t("originals.covered")} checked={chosen.includes(candidate.path)} disabled={preview.armed !== null} onChange={(event) => { onChoose(candidate.path, event.currentTarget.checked); }} />;
  }
  const kept = preview.protected.find(ofFolder);
  return (
    <Stack gap={2} data-testid="original-kept">
      <Text size="sm" fw={500}>
        {title}
      </Text>
      <Text size="sm" c="orange">
        {summary.missing.length > 0 ? t("originals.kept") : t("originals.keptWhy")}
      </Text>
      {summary.missing.map((item) => (
        <Text key={item} size="sm" c="dimmed">
          <InlineText text={item} />
        </Text>
      ))}
      {summary.missing.length === 0 && (
        <Text size="sm" c="dimmed">
          {kept === undefined ? t("originals.noRecords") : tHealth(`retention.why.${kept.why}`)}
        </Text>
      )}
      {summary.missing.length === 0 && kept !== undefined && kept.detail !== "" && (
        <Text size="xs" c="dimmed" dir="auto" style={{ overflowWrap: "anywhere" }}>
          {reasonOf(kept.words, kept.detail)}
        </Text>
      )}
    </Stack>
  );
};

/** The exact files that go, shift by shift, and whether Git can bring them back. */
const Files = ({ going }: Readonly<{ going: readonly RetentionCandidate[] }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  return (
    <Stack gap="xs">
      <Text size="sm">{t("originals.confirmAbout")}</Text>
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

/** What a deletion did: each folder that went, and each left with why. */
const Outcome = ({ applied }: Readonly<{ applied: RetentionApplied }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const reasonOf = useLeftReason();
  const left = [...applied.skipped, ...applied.failed.map(({ path, error, words }) => ({ path, reason: error, words }))];
  return (
    <Alert color={left.length === 0 ? "teal" : "orange"} variant="light" role="status" data-testid="originals-outcome">
      {applied.removed.length > 0 && <Text size="sm">{t("originals.removed")}</Text>}
      <List size="sm">{applied.removed.map(({ path }) => <List.Item key={path}><bdi>{folderOf(path)}</bdi></List.Item>)}</List>
      {left.length > 0 && <Text size="sm">{t("originals.skipped")}</Text>}
      <List size="sm">
        {left.map(({ path, reason, words }) => (
          <List.Item key={path}>
            <bdi>{folderOf(path)}</bdi>
            <Text size="xs" c="dimmed" dir="auto" style={{ overflowWrap: "anywhere" }}>
              {reasonOf(words, reason)}
            </Text>
          </List.Item>
        ))}
      </List>
    </Alert>
  );
};

/**
 * Deleting the original records of shifts whose summary in History was checked against them. The person
 * chooses shifts, then sees every file that would go, and only their yes to that list deletes it. A shift
 * whose summary leaves out a completed item cannot be chosen, and the items are named.
 */
export const DeleteOriginals = ({ projectId, summaries }: Readonly<{ projectId: string; summaries: readonly DeliverySummary[] }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const { t: tCommon } = useTranslation();
  const queryClient = useQueryClient();
  const { call, busy, error } = useClick();
  const [opened, setOpened] = useState(false);
  const [chosen, setChosen] = useState<readonly string[]>([]);
  const [reviewing, setReviewing] = useState(false);
  const [applied, setApplied] = useState<RetentionApplied | null>(null);
  const originals = useOriginals(projectId, opened);
  const there = summaries.filter((summary) => summary.records !== null);
  const uncovered = new Set(there.filter((summary) => summary.missing.length > 0).map((summary) => summary.folder));
  const candidates = (originals.data?.candidates ?? []).filter(({ path }) => !uncovered.has(folderOf(path)));
  const going = candidates.filter(({ path }) => chosen.includes(path));
  const armed = originals.data?.armed ?? null;
  const paths = candidates.map(({ path }) => path);
  const restart = () => {
    setChosen([]);
    setReviewing(false);
  };
  useAction(
    () => ({
      descriptor: {
        key: DELETE_KEY,
        kind: ACTION_KINDS.destructive,
        description: "Delete the original records of the named filed shifts, whose delivery summaries cover every item they completed, as the open dialog lists them. Each is checked again first; one that changed is left.",
        on: { projectId },
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: { paths: { type: "array", minItems: 1, items: { type: "string", enum: paths }, description: "The shift folders the person confirmed." } }, required: ["paths"], additionalProperties: false },
      },
      isAvailable: () => opened && paths.length > 0 && armed === null,
      run: async (args) => {
        const named = Array.isArray(args.paths) ? args.paths : [];
        const approved = candidates.filter(({ path }) => named.includes(path)).map(({ path, fingerprint }) => ({ path, fingerprint }));
        const answer = await deleteOriginals(projectId, approved);
        setApplied(answer);
        restart();
        await Promise.all([QUERY_KEYS.history(projectId), QUERY_KEYS.shifts(projectId), QUERY_KEYS.projectHealth(projectId)].map((queryKey) => queryClient.invalidateQueries({ queryKey })));
        return answer;
      },
    }),
    [projectId, opened, candidates.map(({ path, fingerprint }) => `${path} ${fingerprint}`).join("|"), armed, queryClient],
  );
  if (there.length === 0 && !opened) return null;
  const leave = tCommon(applied === null ? "actions.cancel" : "actions.close");
  const close = () => {
    setOpened(false);
    setApplied(null);
    restart();
  };
  return (
    <Group justify="flex-end">
      <Button size="xs" variant="default" leftSection={<IconTrash size={14} />} onClick={() => { setOpened(true); }}>
        {t("originals.open")}
      </Button>
      <Dialog opened={opened} onClose={close} title={t("originals.title")} size="lg">
        <Stack gap="md" data-testid="delete-originals">
          <Text size="sm">{t("originals.about")}</Text>
          {applied !== null && <Outcome applied={applied} />}
          {error !== null && <StateView state={{ kind: "failed", message: error }} />}
          <QueryState isPending={originals.isPending} error={originals.error} hasData={originals.data !== undefined} onRetry={() => void originals.refetch()}>
            {originals.data !== undefined && (
              <>
                {armed !== null && <RunningShift projectId={projectId} shiftId={armed} />}
                {there.length === 0 && <Text size="sm" c="dimmed">{t("originals.nothing")}</Text>}
                {reviewing ? (
                  <Files going={going} />
                ) : (
                  there.map((summary) => (
                    <Original key={summary.folder} summary={summary} preview={originals.data} chosen={chosen} onChoose={(path, on) => { setChosen((before) => (on ? [...before, path] : before.filter((one) => one !== path))); }} />
                  ))
                )}
              </>
            )}
          </QueryState>
          <Group justify="flex-end" gap="xs">
            {!reviewing && armed === null && paths.length > 0 && going.length === 0 && (
              <Text size="xs" c="dimmed">
                {t("originals.chooseFirst")}
              </Text>
            )}
            <Button variant="default" onClick={reviewing ? () => { setReviewing(false); } : close}>
              {reviewing ? t("originals.back") : leave}
            </Button>
            {reviewing ? (
              <Button color="red" loading={busy !== null} disabled={going.length === 0 || armed !== null} onClick={() => { call(DELETE_KEY, { paths: going.map(({ path }) => path) }); }}>
                {t("originals.confirm")}
              </Button>
            ) : (
              <Button disabled={going.length === 0 || armed !== null} onClick={() => { setReviewing(true); }}>
                {t("originals.review")}
              </Button>
            )}
          </Group>
        </Stack>
      </Dialog>
    </Group>
  );
};
