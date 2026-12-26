import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { CLEAN_WHYS, type CleanDid, type CleanHistoryEntry, type CleanPass, type CleanReason } from "@contracts/health";
import { ACTION_KINDS } from "@contracts/catalog";
import { AGENT_ROLES } from "@contracts/shifts";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { inOwnOrder, leftToRight } from "@core/direction";
import { Alert, Badge, Button, Group, Select, Spoiler, Stack, Text, Tooltip } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useProjectShifts } from "@shared/decisions/ask-owner";
import { useFormat } from "@shared/format";
import { projectById, useProjects } from "@shared/projects/use-projects";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { applyClean, previewClean, useCleanHistory, useCleanPreview } from "./api";
import { pathInProject } from "@shared/projects/path-in-project";
import { bytesOf } from "./clean";
import { LeftWorktrees } from "./LeftWorktrees";
import { ListRow, WrappedPath } from "@shared/ui/listed";
import { Part } from "./parts";
import { Retention } from "./Retention";
import { useClick } from "@shared/catalog/use-click";
import { projectIdField } from "@shared/catalog/arguments";
import { plainWords } from "@shared/markdown/parse";


/** The shift picker's value for every shift of the project. */
const ALL_SHIFTS = "";
const PREVIEW_KEY = "maintenance.preview";
const CLEAN_KEY = "maintenance.clean";

const shiftOf = (value: unknown): string | null => (typeof value === "string" && value !== ALL_SHIFTS ? value : null);

/** Says why a leftover goes or stays, in the reader's language, or in the core's own words for a reason the app does not know. */
const useReasonText = (): ((reason: CleanReason) => string) => {
  const { t } = useTranslation(NAMESPACES.health);
  return ({ reason, why, keepDays }) => (why === undefined || !CLEAN_WHYS.includes(why) ? reason : t(`maintenance.why.${why}`, { days: t("retention.days", { count: keepDays ?? 0 }) }));
};

/** The files Cleaner leaves, by the reason it gives, in the order the reasons first appear. */
const byReason = (skipped: CleanPass["skipped"], text: (reason: CleanReason) => string): Map<string, CleanPass["skipped"][number][]> => {
  const grouped = new Map<string, CleanPass["skipped"][number][]>();
  for (const skip of skipped) {
    const reason = text(skip);
    grouped.set(reason, [...(grouped.get(reason) ?? []), skip]);
  }
  return grouped;
};

/** About three paths; a reason shared by more files folds its list to them. */
const SKIPPED_FOLD = 72;

/** What Cleaner found: what it would take, what it leaves and why, and what it never takes. */
const PassView = ({ pass, projectPath }: Readonly<{ pass: CleanPass; projectPath: string | null }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const { t: tCommon } = useTranslation(NAMESPACES.common);
  const format = useFormat();
  const reasonText = useReasonText();
  const where = (path: string) => pathInProject(projectPath, path);
  return (
    <Stack gap="md">
      {pass.candidates.length > 0 && (
        <Part title={t("maintenance.candidates")}>
          {pass.candidates.map((candidate) => (
            <ListRow key={candidate.path} testId="clean-candidate">
              <Group gap="xs" wrap="wrap">
                <WrappedPath path={where(candidate.path)} />
                <Tooltip label={t("maintenance.keyHint")}>
                  <Badge size="sm" variant="default" tt="none" dir="ltr">
                    {candidate.key}
                  </Badge>
                </Tooltip>
                <Text size="xs" c="dimmed" data-testid="clean-size">
                  {format.bytes(candidate.bytes)}
                </Text>
              </Group>
              <Text size="sm" style={{ overflowWrap: "anywhere" }}>
                {reasonText(candidate)}
              </Text>
              {candidate.depends.length > 0 && (
                <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
                  {t("maintenance.madeFrom", { keys: format.names(candidate.depends) })}
                </Text>
              )}
            </ListRow>
          ))}
        </Part>
      )}
      {pass.skipped.length > 0 && (
        <Part title={t("maintenance.skipped")}>
          {/* One row per reason: the files that share it are listed under it, folded when there are many. */}
          {[...byReason(pass.skipped, reasonText)].map(([reason, skips]) => (
            <ListRow key={reason} testId="clean-skip">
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
                    <WrappedPath key={skip.path} path={where(skip.path)} />
                  ))}
                </Stack>
              </Spoiler>
            </ListRow>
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
            <WrappedPath path={pathInProject(projectPath, file.path)} />
            <Text size="xs" c="dimmed">
              {format.bytes(file.bytes)}
            </Text>
          </Group>
        ))}
        {failed.length > 0 && <Text size="sm">{t("maintenance.failed", { count: failed.length })}</Text>}
        {failed.map((file) => (
          <Stack key={file.path} gap={2} data-testid="clean-failed">
            <WrappedPath path={pathInProject(projectPath, file.path)} />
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

/** What a recorded pass did: what it removed, or only found, then what it left and what it could not remove. */
const usePassText = (): ((did: CleanDid) => string) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  return ({ removed, files, bytes, changed, failed }) => {
    const size = format.bytes(bytes);
    if (!removed) return t("maintenance.looked", { number: format.number(files), size });
    return [
      t("maintenance.removed", { count: files, size }),
      ...(changed > 0 ? [t("maintenance.changed", { count: changed })] : []),
      ...(failed > 0 ? [t("maintenance.notRemoved", { number: format.number(failed) })] : []),
    ].join(" ");
  };
};

/** Every pass the project's shifts recorded, newest first; nothing before the first. */
const HistoryList = ({ projectId, titleOf }: Readonly<{ projectId: string; titleOf: (shift: string) => string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const passText = usePassText();
  const history = useCleanHistory(projectId);
  const entries: readonly CleanHistoryEntry[] = history.data?.entries ?? [];
  if (history.data !== undefined && entries.length === 0) return null;
  return (
    <Part title={t("maintenance.history")}>
      <QueryState isPending={history.isPending} error={history.error} hasData={history.data !== undefined} onRetry={() => void history.refetch()}>
        {entries.map((entry, index) => (
          <Text key={`${entry.shift} ${entry.at} ${String(index)}`} size="sm" data-testid="clean-history" style={{ overflowWrap: "anywhere" }}>
            <Text span size="xs" c="dimmed">
              {format.span(entry.at)}
            </Text>{" "}
            · {t("shift", { shift: titleOf(entry.shift) })} · {entry.did == null ? entry.text : passText(entry.did)}
          </Text>
        ))}
      </QueryState>
    </Part>
  );
};

/**
 * Classic Maintenance: what Cleaner would take from the project's leftovers, or from one shift's,
 * and, once the person confirms, taking it; then historical retention. Looking changes nothing.
 */
export const Maintenance = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const { click, busy, error } = useClick();
  const queryClient = useQueryClient();
  const projects = useProjects();
  const read = useProjectShifts(projectId);
  const [shift, setShift] = useState<string>(ALL_SHIFTS);
  const [confirming, setConfirming] = useState(false);
  const [applied, setApplied] = useState<CleanPass | null>(null);
  const chosen = shiftOf(shift);
  const preview = useCleanPreview(projectId, chosen);
  const projectPath = projectById(projects.data, projectId)?.path ?? null;
  const shifts = (read.data?.shifts ?? []).filter((one) => one.role === AGENT_ROLES.coordinator);
  const ids = shifts.map((one) => one.id);
  /** A shift by its title, or by its folder's name when it has none or is filed since. */
  const titleOf = (id: string): string => {
    const title = shifts.find((one) => one.id === id)?.title ?? "";
    return title === "" ? leftToRight(id) : inOwnOrder(plainWords(title));
  };
  const candidates = preview.data?.candidates ?? [];

  const shiftArguments = {
    type: "object" as const,
    properties: {
      projectId: projectIdField(projectId),
      shift: { type: "string" as const, enum: [ALL_SHIFTS, ...ids], description: "One shift of the project, or empty for every shift." },
    },
    required: ["projectId"],
    additionalProperties: false as const,
  };

  useAction(
    () => ({
      descriptor: {
        key: PREVIEW_KEY,
        kind: ACTION_KINDS.read,
        description: "Preview what Cleaner would remove from the project's leftovers, or one shift's: each candidate and why, what it skips, worktrees to review. Changes nothing.",
        projectArgument: "projectId",
        arguments: shiftArguments,
      },
      run: async (args) => {
        const named = shiftOf(args.shift);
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
        description: "Remove the leftovers Cleaner finds now in the project, or in one shift, and record the pass in the log of each shift it covers. Records, logs, evidence, source files and worktrees are never taken.",
        projectArgument: "projectId",
        arguments: shiftArguments,
      },
      run: async (args) => {
        const pass = await applyClean(projectId, shiftOf(args.shift));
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
    void click(CLEAN_KEY, { projectId, shift });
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
              label={t("maintenance.shifts")}
              data={[{ value: ALL_SHIFTS, label: t("maintenance.allShifts") }, ...shifts.map((one) => ({ value: one.id, label: one.title === "" ? one.id : plainWords(one.title) }))]}
              value={shift}
              onChange={(value) => {
                setShift(value ?? ALL_SHIFTS);
                setApplied(null);
              }}
              allowDeselect={false}
              searchable
              nothingFoundMessage={tCommon("states.noMatch")}
            />
            <Button variant="default" loading={preview.isFetching} onClick={() => void preview.refetch()}>
              {t("refresh")}
            </Button>
            {candidates.length > 0 && (
              <Button color="red" loading={busy === CLEAN_KEY} onClick={() => { setConfirming(true); }}>
                {t("maintenance.confirm")}
              </Button>
            )}
          </Group>
          {error !== null && <StateView state={{ kind: "failed", message: error }} />}
          {applied !== null && <AppliedView pass={applied} projectPath={projectPath} />}
          <QueryState isPending={preview.isPending} error={preview.error} hasData={preview.data !== undefined} onRetry={() => void preview.refetch()}>
            {preview.data !== undefined && (
              <>
                <Text size="sm" data-testid="clean-summary">
                  {candidates.length === 0 ? t("maintenance.noCandidates") : t("maintenance.summary", { count: candidates.length, size: format.bytes(bytesOf(candidates)) })}
                </Text>
                <PassView pass={preview.data} projectPath={projectPath} />
              </>
            )}
          </QueryState>
          <HistoryList projectId={projectId} titleOf={titleOf} />
        </Stack>
        <ConfirmDialog opened={confirming} title={t("maintenance.confirmTitle", { count: candidates.length, size: format.bytes(bytesOf(candidates)) })} body={t("maintenance.confirmBody")} action={t("maintenance.confirm")} onClose={() => { setConfirming(false); }} onConfirm={apply} />
      </Section>
      <LeftWorktrees projectId={projectId} />
      <Retention projectId={projectId} where={(path) => pathInProject(projectPath, path)} />
    </>
  );
};
