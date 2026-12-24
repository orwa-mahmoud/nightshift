import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import type { RetentionApplied, RetentionCandidate, RetentionExported, RetentionRestored } from "@contracts/health";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Alert, Button, Group, Stack, Text } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { useRecordsName } from "@shared/projects/use-projects";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { bytesOf } from "./clean";
import { Fold, Part, type Where } from "./parts";
import { applyRetention, exportRetention, previewRetention, restoreRetention, retentionKey, useRetentionPreview } from "./retention-api";
import { pathsArgument } from "./sharing-choices";
import { useClick } from "@shared/catalog/use-click";
import { projectArguments } from "./health";
import { projectIdField, requiredTextArgument } from "@shared/catalog/arguments";
import { AppliedView, CandidateView, ExportResult, KeptView, PathAction, PoliciesView, RestoreResult, StorageView } from "./RetentionViews";

const PREVIEW_KEY = "retention.preview";
const APPLY_KEY = "retention.apply";
const EXPORT_KEY = "retention.export";
const RESTORE_KEY = "retention.restore";

/** A candidate as an apply or export names it: the path, and what it was when the person saw it. */
const approvalOf = ({ path, fingerprint }: RetentionCandidate) => ({ path, fingerprint });

/** The candidates an assistant's call names, each one of the preview on screen, read loudly. */
const namedCandidates = (value: unknown, candidates: readonly RetentionCandidate[]): RetentionCandidate[] => {
  const named = pathsArgument(value, candidates.map((candidate) => candidate.path));
  return candidates.filter((candidate) => named.includes(candidate.path));
};

/**
 * Historical retention: storage by category, what the policies would expire and why, what is kept and why,
 * export and restore, and removing exactly the candidates the person approved from a preview.
 * Looking changes nothing; nothing is ever removed from Git history.
 */
export const Retention = ({ projectId, where }: Readonly<{ projectId: string; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const queryClient = useQueryClient();
  const { click, busy, error } = useClick();
  // Each says beside its own field why it did not run.
  const exporting = useClick();
  const restoring = useClick();
  const preview = useRetentionPreview(projectId);
  const name = useRecordsName(projectId);
  const records = name === undefined ? "the storage location" : `${name}/`;
  const [chosen, setChosen] = useState<readonly string[]>([]);
  const [confirming, setConfirming] = useState(false);
  const [applied, setApplied] = useState<RetentionApplied | null>(null);
  const [exported, setExported] = useState<RetentionExported | null>(null);
  const [restored, setRestored] = useState<RetentionRestored | null>(null);
  const candidates = preview.data?.candidates ?? [];
  const armed = preview.data?.armed ?? null;
  const paths = candidates.map((candidate) => candidate.path);
  /** The candidates as they are now: one that changes keeps its path, and is approved by what it holds. */
  const standing = candidates.map(({ path, fingerprint }) => `${path} ${fingerprint}`).join("|");
  const approved = candidates.filter((candidate) => chosen.includes(candidate.path));
  const unrecoverable = approved.filter((candidate) => !candidate.exported).length;
  const refresh = () => queryClient.invalidateQueries({ queryKey: retentionKey(projectId) });

  const project = projectIdField(projectId);
  const candidatePaths = (description: string) => ({ type: "array", minItems: 1, items: { type: "string", enum: paths }, description });

  useAction(
    () => ({
      descriptor: {
        key: PREVIEW_KEY,
        kind: ACTION_KINDS.read,
        description: "Preview historical retention: storage by category, the policies and their precedence, each candidate with its rule, dependencies, reason, bytes, Git tracking, effect on other clones and recoverability, and what is kept and why. Changes nothing.",
        projectArgument: "projectId",
        arguments: projectArguments(projectId),
      },
      run: () => queryClient.query({ queryKey: retentionKey(projectId), queryFn: () => previewRetention(projectId) }),
    }),
    [projectId, queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: APPLY_KEY,
        kind: ACTION_KINDS.destructive,
        description: "Remove exactly the named candidates of the current retention preview, as it showed them. Each is rechecked under the site lock; one that changed, became unsafe or gained a reference is skipped with its reason. Removal is local: Git history and other clones keep tracked copies.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: { projectId: project, paths: candidatePaths("Candidates of the preview to remove.") }, required: ["projectId", "paths"], additionalProperties: false },
      },
      isAvailable: () => paths.length > 0 && armed === null,
      run: async (args) => {
        const answer = await applyRetention(projectId, { approved: namedCandidates(args.paths, candidates).map(approvalOf) });
        setApplied(answer);
        setChosen([]);
        await refresh();
        return answer;
      },
    }),
    [projectId, standing, armed, queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: EXPORT_KEY,
        kind: ACTION_KINDS.write,
        description: `Export retention candidates, the named ones or every one, to a compressed archive in a folder outside ${records}, with a manifest of SHA-256 digests, verified by reading it back. Removes nothing.`,
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { projectId: project, dir: { type: "string", minLength: 1, description: "The whole path of the folder the archive is written to; ~ is the person's home folder." }, paths: candidatePaths("Candidates to export; left out, every candidate.") },
          required: ["projectId", "dir"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const dir = requiredTextArgument(args, "dir");
        const answer = await exportRetention(projectId, args.paths === undefined ? { dir } : { dir, approved: namedCandidates(args.paths, candidates).map(approvalOf) });
        setExported(answer);
        await refresh();
        return answer;
      },
    }),
    [projectId, standing, records, queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: RESTORE_KEY,
        kind: ACTION_KINDS.write,
        description: "Restore an exported retention archive into the project, verified against its manifest. A file already there is never overwritten.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: { projectId: project, archive: { type: "string", minLength: 1, description: "The whole path of the archive an export wrote; ~ is the person's home folder." } }, required: ["projectId", "archive"], additionalProperties: false },
      },
      run: async (args) => {
        const answer = await restoreRetention(projectId, { archive: requiredTextArgument(args, "archive") });
        setRestored(answer);
        await refresh();
        return answer;
      },
    }),
    [projectId, queryClient],
  );

  const apply = () => {
    setConfirming(false);
    setApplied(null);
    void click(APPLY_KEY, { projectId, paths: approved.map((candidate) => candidate.path) });
  };

  const exportTo = (dir: string) => {
    setExported(null);
    void exporting.click(EXPORT_KEY, approved.length === 0 ? { projectId, dir } : { projectId, dir, paths: approved.map((candidate) => candidate.path) });
  };

  return (
    <Section title={t("retention.title")}>
      <Stack gap="md" data-testid="retention">
        <Text size="sm" c="dimmed">
          {t("retention.intro")}
        </Text>
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
        {applied !== null && <AppliedView applied={applied} where={where} />}
        <QueryState isPending={preview.isPending} error={preview.error} hasData={preview.data !== undefined} onRetry={() => void preview.refetch()}>
          {preview.data !== undefined && (
            <Stack gap="md">
              {armed !== null && (
                <Alert color="orange" variant="light" data-testid="retention-armed">
                  {t("retention.armed", { shift: leftToRight(armed) })}
                </Alert>
              )}
              <Part title={t("retention.candidates")}>
                <Text size="sm" data-testid="retention-summary">
                  {candidates.length === 0 ? t("retention.nothing") : t("retention.summary", { count: candidates.length, size: format.bytes(bytesOf(candidates)) })}
                </Text>
                {candidates.length > 0 && (
                  <Text size="sm" c="dimmed">
                    {t("retention.gitNote")}
                  </Text>
                )}
                {candidates.map((candidate) => (
                  <CandidateView
                    key={candidate.path}
                    candidate={candidate}
                    where={where}
                    approved={chosen.includes(candidate.path)}
                    onApprove={(on) => { setChosen((before) => (on ? [...before, candidate.path] : before.filter((path) => path !== candidate.path))); }}
                  />
                ))}
                {candidates.length > 0 && (
                  <Group gap="sm" wrap="wrap">
                    <Button color="red" loading={busy === APPLY_KEY} disabled={approved.length === 0 || armed !== null} onClick={() => { setConfirming(true); }}>
                      {t("retention.apply")}
                    </Button>
                    <Button variant="subtle" onClick={() => { setChosen(paths); }}>
                      {t("retention.approveAll")}
                    </Button>
                  </Group>
                )}
              </Part>
              <StorageView preview={preview.data} />
              <Fold title={t("retention.rules")}>
                <PoliciesView preview={preview.data} />
                <KeptView preview={preview.data} where={where} />
              </Fold>
            </Stack>
          )}
        </QueryState>
        <Fold title={t("retention.exportRestore")}>
          <Part title={t("retention.export")}>
            <Text size="sm" c="dimmed">
              {t("retention.exportIntro")}
            </Text>
            {candidates.length === 0 ? (
              <Text size="sm">{t("retention.nothing")}</Text>
            ) : (
              <>
                <Text size="sm">{t(approved.length === 0 ? "retention.exportsAll" : "retention.exportsApproved")}</Text>
                <PathAction label={t("retention.exportDir")} hint={t("retention.exportHint")} button={t("retention.exportButton")} busy={exporting.busy !== null} onRun={exportTo} />
              </>
            )}
            {exporting.error !== null && <StateView state={{ kind: "failed", message: exporting.error }} />}
            {exported !== null && <ExportResult exported={exported} where={where} />}
          </Part>
          <Part title={t("retention.restore")}>
            <Text size="sm" c="dimmed">
              {t("retention.restoreIntro")}
            </Text>
            <PathAction label={t("retention.restoreArchive")} hint={t("retention.restoreHint")} button={t("retention.restoreButton")} busy={restoring.busy !== null} onRun={(archive) => { setRestored(null); void restoring.click(RESTORE_KEY, { projectId, archive }); }} />
            {restoring.error !== null && <StateView state={{ kind: "failed", message: restoring.error }} />}
            {restored !== null && <RestoreResult restored={restored} where={where} />}
          </Part>
        </Fold>
      </Stack>
      <ConfirmDialog opened={confirming} title={t("retention.confirmTitle", { count: approved.length, size: format.bytes(bytesOf(approved)) })} body={
        <Stack gap="sm">
          <Text size="sm">{t("retention.confirmBody")}</Text>
          {unrecoverable > 0 && (
            <Text size="sm" c="red" data-testid="retention-confirm-unrecoverable">
              {t("retention.confirmUnrecoverable", { count: unrecoverable })}
            </Text>
          )}
        </Stack>
      } action={t("retention.confirm")} onClose={() => { setConfirming(false); }} onConfirm={apply} />
    </Section>
  );
};
