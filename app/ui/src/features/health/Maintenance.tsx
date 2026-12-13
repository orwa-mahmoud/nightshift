import type { CleanHistoryEntry, CleanPass } from "@contracts/health";
import { ACTION_KINDS } from "@contracts/catalog";
import { RUN_ROLES } from "@contracts/runs";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Badge, Button, Code, Group, Modal, Paper, Select, Stack, Text, Title } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { clickCall, useAction, useCatalog } from "@shared/catalog/context";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";
import { useProjectRuns } from "@shared/decisions/ask-owner";
import { useFormat } from "@shared/format";
import { useProjects } from "@shared/projects/use-projects";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { applyClean, previewClean, useCleanHistory, useCleanPreview } from "./api";
import { bytesOf, pathInProject } from "./clean";

/** The run picker's value for every run of the project. */
const ALL_RUNS = "";
const PREVIEW_KEY = "maintenance.preview";
const CLEAN_KEY = "maintenance.clean";

const runOf = (value: unknown): string | null => (typeof value === "string" && value !== ALL_RUNS ? value : null);

/** A path, read left to right in every language, wrapped anywhere. */
const PathText = ({ path }: Readonly<{ path: string }>) => (
  <Code dir="ltr" style={{ overflowWrap: "anywhere" }}>
    {path}
  </Code>
);

const Row = ({ testId, children }: Readonly<{ testId: string; children: ReactNode }>) => (
  <Paper withBorder radius="md" p="sm" data-testid={testId}>
    <Stack gap={4}>{children}</Stack>
  </Paper>
);

const Part = ({ title, children }: Readonly<{ title: string; children: ReactNode }>) => (
  <Stack gap="xs">
    <Title order={3} size="h6">
      {title}
    </Title>
    {children}
  </Stack>
);

/** What Cleaner found: what it would take, what it leaves and why, the worktrees to review, and what it never takes. */
const PassView = ({ pass, projectPath }: Readonly<{ pass: CleanPass; projectPath: string | null }>) => {
  const { t } = useTranslation(NAMESPACES.health);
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
          {pass.skipped.map((skip) => (
            <Row key={skip.path} testId="clean-skip">
              <Group gap="xs" wrap="wrap">
                <PathText path={where(skip.path)} />
                <Badge size="sm" variant="default" tt="none" dir="ltr">
                  {skip.key}
                </Badge>
              </Group>
              <Text size="sm" c="dimmed" style={{ overflowWrap: "anywhere" }}>
                {skip.reason}
              </Text>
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
 * and, once the person confirms, taking it. Looking changes nothing.
 */
export const Maintenance = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const queryClient = useQueryClient();
  const projects = useProjects();
  const runs = useProjectRuns(projectId);
  const [run, setRun] = useState<string>(ALL_RUNS);
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [applied, setApplied] = useState<CleanPass | null>(null);
  const chosen = runOf(run);
  const preview = useCleanPreview(projectId, chosen);
  const projectPath = projects.data?.projects.find((project) => project.id === projectId)?.path ?? null;
  const shifts = (runs.data?.runs ?? []).filter((one) => one.role === RUN_ROLES.shift);
  const ids = shifts.map((one) => one.id);
  const candidates = preview.data?.candidates ?? [];

  const runArguments = {
    type: "object" as const,
    properties: {
      projectId: { type: "string" as const, enum: [projectId], description: "The project's id." },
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
    setError(null);
    setApplied(null);
    setBusy(true);
    catalog
      .execute(clickCall(CLEAN_KEY, { projectId, run }))
      .then(
        (receipt) => { if (receipt.status !== "executed") setError(problemOf(receipt)); },
        (cause: unknown) => { setError(cause instanceof ApiError ? tCommon(`errors.${cause.code}`) : String(cause)); },
      )
      .finally(() => { setBusy(false); });
  };

  return (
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
          <Button color="red" loading={busy} disabled={candidates.length === 0} onClick={() => { setConfirming(true); }}>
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
  );
};
