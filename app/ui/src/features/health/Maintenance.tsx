import type { CleanHistoryEntry, CleanPass } from "@contracts/health";
import { ACTION_KINDS } from "@contracts/catalog";
import { RUN_ROLES } from "@contracts/runs";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Badge, Button, Code, Group, Modal, Select, Spoiler, Stack, Text } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useProjectRuns } from "@shared/decisions/ask-owner";
import { useFormat } from "@shared/format";
import { projectById, useProjects } from "@shared/projects/use-projects";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { applyClean, previewClean, useCleanHistory, useCleanPreview } from "./api";
import { bytesOf, pathInProject } from "./clean";
import { Part, PathText, Row } from "./parts";
import { Retention } from "./Retention";
import { useClick } from "@shared/catalog/use-click";
import { projectIdField } from "@shared/catalog/arguments";


/** The run picker's value for every run of the project. */
const ALL_RUNS = "";
const PREVIEW_KEY = "maintenance.preview";
const CLEAN_KEY = "maintenance.clean";

const runOf = (value: unknown): string | null => (typeof value === "string" && value !== ALL_RUNS ? value : null);

/** The files Cleaner leaves, by the reason it gives, in the order the reasons first appear. */
const byReason = (skipped: CleanPass["skipped"]): Map<string, CleanPass["skipped"][number][]> => {
  const grouped = new Map<string, CleanPass["skipped"][number][]>();
  for (const skip of skipped) grouped.set(skip.reason, [...(grouped.get(skip.reason) ?? []), skip]);
  return grouped;
};

/** About three paths; a reason shared by more files folds its list to them. */
const SKIPPED_FOLD = 72;

/** What Cleaner found: what it would take, what it leaves and why, the worktrees to review, and what it never takes. */
const PassView = ({ pass, projectPath }: Readonly<{ pass: CleanPass; projectPath: string | null }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const { t: tCommon } = useTranslation(NAMESPACES.common);
  const format = useFormat();
  const where = (path: string) => pathInProject(projectPath, path);
  return (
    <Stack gap="md">
      <Part title={t("maintenance.candidates")}>
        {pass.candidates.length === 0 ? (
          <Text size="sm" c="dimmed">
            {t("maintenance.noCandidates")}
          </Text>
        ) : (
          pass.candidates.map((candidate) => (
            <Row key={candidate.path} testId="clean-candidate">
              <Group gap="xs" wrap="wrap">
                <PathText path={where(candidate.path)} />
                <Badge size="sm" variant="default" tt="none" dir="ltr">
                  {candidate.key}
                </Badge>
                <Text size="xs" c="dimmed" data-testid="clean-size">
                  {format.bytes(candidate.bytes)}
                </Text>
              </Group>
              <Text size="sm" style={{ overflowWrap: "anywhere" }}>
                {candidate.reason}
              </Text>
              {candidate.depends.length > 0 && (
                <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
                  {t("maintenance.madeFrom", { keys: candidate.depends.join(", ") })}
                </Text>
              )}
            </Row>
          ))
        )}
      </Part>
      {pass.skipped.length > 0 && (
        <Part title={t("maintenance.skipped")}>
          {/* One row per reason: the files that share it are listed under it, folded when there are many. */}
          {[...byReason(pass.skipped)].map(([reason, skips]) => (
            <Row key={reason} testId="clean-skip">
              <Group gap="xs" wrap="nowrap" justify="space-between">
                <Text size="sm" style={{ overflowWrap: "anywhere" }}>
                  {reason}
                </Text>
                <Badge size="sm" variant="light" color="gray">
                  {t("maintenance.files", { count: skips.length })}
                </Badge>
              </Group>
              <Spoiler maxHeight={SKIPPED_FOLD} showLabel={tCommon("longText.more")} hideLabel={tCommon("longText.less")}>
                <Stack gap={4}>
                  {skips.map((skip) => (
                    <PathText key={skip.path} path={where(skip.path)} />
                  ))}
                </Stack>
              </Spoiler>
            </Row>
          ))}
        </Part>
      )}
      {pass.worktrees.length > 0 && (
        <Part title={t("maintenance.worktrees")}>
          {pass.worktrees.map((worktree) => (
            <Row key={worktree.path} testId="clean-worktree">
              <PathText path={where(worktree.path)} />
              <Text size="sm">
                {t("maintenance.branch")}: <Code dir="ltr">{worktree.branch}</Code> · {t("maintenance.changes", { count: worktree.changes })}
              </Text>
              <Text size="xs" c="orange">
                {t("maintenance.reviewIt")}
              </Text>
            </Row>
          ))}
        </Part>
      )}
      <Text size="sm" c="dimmed" data-testid="clean-protected">
        {t("maintenance.protected", { count: pass.protected.files, kinds: t("maintenance.kinds", { count: pass.protected.kinds }) })}
      </Text>
    </Stack>
  );
};

/** What an apply did: what it removed, what it could not remove and why, and what it left because it changed. */
const AppliedView = ({ pass, projectPath }: Readonly<{ pass: CleanPass; projectPath: string | null }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const removed = pass.removed ?? [];
  const failed = pass.failed ?? [];
  const changed = pass.changedSinceFound ?? 0;
  return (
    <Alert color={failed.length > 0 ? "orange" : "teal"} variant="light" role="status" data-testid="clean-applied">
      <Stack gap="xs">
        <Text size="sm">{t("maintenance.removed", { count: removed.length, size: format.bytes(bytesOf(removed)) })}</Text>
        {removed.map((file) => (
          <Group key={file.path} gap="xs" wrap="wrap" data-testid="clean-removed">
            <PathText path={pathInProject(projectPath, file.path)} />
            <Text size="xs" c="dimmed">
              {format.bytes(file.bytes)}
            </Text>
          </Group>
        ))}
        {failed.length > 0 && <Text size="sm">{t("maintenance.failed", { count: failed.length })}</Text>}
        {failed.map((file) => (
          <Stack key={file.path} gap={2} data-testid="clean-failed">
            <PathText path={pathInProject(projectPath, file.path)} />
            <Text size="xs" c="red" style={{ overflowWrap: "anywhere" }}>
              {file.error}
            </Text>
          </Stack>
        ))}
        {changed > 0 && (
          <Text size="sm" data-testid="clean-changed">
            {t("maintenance.changed", { count: changed })}
          </Text>
        )}
      </Stack>
    </Alert>
  );
};

/** Every pass the project's runs recorded, newest first, as the shift log wrote it. */
const HistoryList = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const history = useCleanHistory(projectId);
  const entries: readonly CleanHistoryEntry[] = history.data?.entries ?? [];
  return (
    <Part title={t("maintenance.history")}>
      <QueryState isPending={history.isPending} error={history.error} hasData={history.data !== undefined} onRetry={() => void history.refetch()}>
        {entries.length === 0 ? (
          <Text size="sm" c="dimmed">
            {t("maintenance.noHistory")}
          </Text>
        ) : (
          entries.map((entry, index) => (
            <Text key={`${entry.run} ${entry.at} ${String(index)}`} size="sm" data-testid="clean-history" style={{ overflowWrap: "anywhere" }}>
              <Text span size="xs" c="dimmed" dir="ltr">
                {entry.at}
              </Text>{" "}
              · {t("run", { run: entry.run })} · {entry.text}
            </Text>
          ))
        )}
      </QueryState>
    </Part>
  );
};

/**
 * Classic Maintenance: what Cleaner would take from the project's leftovers, or from one run's,
 * and, once the person confirms, taking it; then historical retention. Looking changes nothing.
 */
export const Maintenance = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const { click, busy, error } = useClick();
  const queryClient = useQueryClient();
  const projects = useProjects();
  const runs = useProjectRuns(projectId);
  const [run, setRun] = useState<string>(ALL_RUNS);
  const [confirming, setConfirming] = useState(false);
  const [applied, setApplied] = useState<CleanPass | null>(null);
  const chosen = runOf(run);
  const preview = useCleanPreview(projectId, chosen);
  const projectPath = projectById(projects.data, projectId)?.path ?? null;
  const shifts = (runs.data?.runs ?? []).filter((one) => one.role === RUN_ROLES.shift);
  const ids = shifts.map((one) => one.id);
  const candidates = preview.data?.candidates ?? [];

  const runArguments = {
    type: "object" as const,
    properties: {
      projectId: projectIdField(projectId),
      run: { type: "string" as const, enum: [ALL_RUNS, ...ids], description: "One run of the project, or empty for every run." },
    },
    required: ["projectId"],
    additionalProperties: false as const,
  };

  useAction(
    () => ({
      descriptor: {
        key: PREVIEW_KEY,
        kind: ACTION_KINDS.read,
        description: "Preview what Cleaner would remove from the project's leftovers, or one run's: each candidate and why, what it skips, worktrees to review. Changes nothing.",
        projectArgument: "projectId",
        arguments: runArguments,
      },
      run: async (args) => {
        const named = runOf(args.run);
        return queryClient.query({ queryKey: QUERY_KEYS.cleanPreview(projectId, named), queryFn: () => previewClean(projectId, named) });
      },
    }),
    [projectId, ids.join("|"), queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: CLEAN_KEY,
        kind: ACTION_KINDS.write,
        description: "Remove the leftovers Cleaner finds now in the project, or in one run, and record the pass in each covered run's shift log. Records, logs, evidence, source files and worktrees are never taken.",
        projectArgument: "projectId",
        arguments: runArguments,
      },
      run: async (args) => {
        const pass = await applyClean(projectId, runOf(args.run));
        setApplied(pass);
        await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.projectHealth(projectId) });
        return pass;
      },
    }),
    [projectId, ids.join("|"), queryClient],
  );

  const apply = () => {
    setConfirming(false);
    setApplied(null);
    void click(CLEAN_KEY, { projectId, run });
  };

  return (
    <>
      <Section title={t("maintenance.title")}>
        <Stack gap="md" data-testid="maintenance">
          <Text size="sm" c="dimmed">
            {t("maintenance.intro")}
          </Text>
          <Group gap="sm" align="flex-end" wrap="wrap">
            <Select
              label={t("maintenance.runs")}
              data={[{ value: ALL_RUNS, label: t("maintenance.allRuns") }, ...shifts.map((one) => ({ value: one.id, label: one.title === "" ? one.id : one.title }))]}
              value={run}
              onChange={(value) => {
                setRun(value ?? ALL_RUNS);
                setApplied(null);
              }}
              allowDeselect={false}
            />
            <Button variant="default" loading={preview.isFetching} onClick={() => void preview.refetch()}>
              {t("refresh")}
            </Button>
            <Button color="red" loading={busy === CLEAN_KEY} disabled={candidates.length === 0} onClick={() => { setConfirming(true); }}>
              {t("maintenance.apply")}
            </Button>
          </Group>
          {error !== null && <StateView state={{ kind: "failed", message: error }} />}
          {applied !== null && <AppliedView pass={applied} projectPath={projectPath} />}
          <QueryState isPending={preview.isPending} error={preview.error} hasData={preview.data !== undefined} onRetry={() => void preview.refetch()}>
            {preview.data !== undefined && (
              <>
                <Text size="sm" data-testid="clean-summary">
                  {t("maintenance.summary", { count: candidates.length, size: format.bytes(bytesOf(candidates)) })}
                </Text>
                <PassView pass={preview.data} projectPath={projectPath} />
              </>
            )}
          </QueryState>
          <HistoryList projectId={projectId} />
        </Stack>
        <Modal opened={confirming} onClose={() => { setConfirming(false); }} title={t("maintenance.confirmTitle", { count: candidates.length, size: format.bytes(bytesOf(candidates)) })} centered>
          <Stack gap="md">
            <Text size="sm">{t("maintenance.confirmBody")}</Text>
            <Group justify="flex-end">
              <Button variant="default" onClick={() => { setConfirming(false); }}>
                {tCommon("actions.cancel")}
              </Button>
              <Button color="red" onClick={apply}>
                {t("maintenance.confirm")}
              </Button>
            </Group>
          </Stack>
        </Modal>
      </Section>
      <Retention projectId={projectId} where={(path) => pathInProject(projectPath, path)} />
    </>
  );
};
