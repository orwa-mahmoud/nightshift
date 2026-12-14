import type { RetentionApplied, RetentionCandidate, RetentionExported, RetentionPolicy, RetentionPreview, RetentionRestored } from "@contracts/health";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Alert, Badge, Button, Checkbox, Code, Group, Modal, Stack, Table, Text, TextInput } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { bytesOf } from "./clean";
import { Folded, Part, PathText, Row } from "./parts";
import { applyRetention, exportRetention, previewRetention, restoreRetention, retentionKey, useRetentionPreview } from "./retention-api";
import { pathsArgument } from "./sharing-choices";
import { useClick } from "./use-click";

const PREVIEW_KEY = "retention.preview";
const APPLY_KEY = "retention.apply";
const EXPORT_KEY = "retention.export";
const RESTORE_KEY = "retention.restore";

/** A path as the project names it. */
type Where = (path: string) => string;

/** A path and the reason given for it, as an apply, export or restore answers. */
interface Reasoned {
  readonly path: string;
  readonly reason: string;
}

/** A candidate as an apply or export names it: the path, and what it was when the person saw it. */
const approvalOf = ({ path, fingerprint }: RetentionCandidate) => ({ path, fingerprint });

/** A required text argument from an assistant's call, read loudly. */
const textArgument = (value: unknown, name: string): string => {
  if (typeof value !== "string" || value.trim() === "") throw new Error(`${name} must be a non-empty path`);
  return value;
};

/** The candidates an assistant's call names, each one of the preview on screen, read loudly. */
const namedCandidates = (value: unknown, candidates: readonly RetentionCandidate[]): RetentionCandidate[] => {
  const named = pathsArgument(value, candidates.map((candidate) => candidate.path));
  return candidates.filter((candidate) => named.includes(candidate.path));
};

/** Paths with the reason each was left, or nothing when none was. */
const ReasonList = ({ items, where, testId }: Readonly<{ items: readonly Reasoned[]; where: Where; testId: string }>) =>
  items.map((one) => (
    <Stack key={one.path} gap={2} data-testid={testId}>
      <PathText path={where(one.path)} />
      <Text size="xs" c="orange" style={{ overflowWrap: "anywhere" }}>
        {one.reason}
      </Text>
    </Stack>
  ));

/** Path patterns from the rules file, as written. */
const PatternList = ({ title, patterns, testId }: Readonly<{ title: string; patterns: readonly string[]; testId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  return (
    <Stack gap={4}>
      <Text size="xs" c="dimmed">
        {title}
      </Text>
      {patterns.length === 0 ? (
        <Text size="sm" c="dimmed">
          {t("retention.none")}
        </Text>
      ) : (
        patterns.map((pattern) => (
          <Group key={pattern} data-testid={testId}>
            <Code dir="ltr">{pattern}</Code>
          </Group>
        ))
      )}
    </Stack>
  );
};

/** Actual storage, category by category. */
const StorageView = ({ preview }: Readonly<{ preview: RetentionPreview }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  return (
    <Part title={t("retention.storage")}>
      <Table data-testid="retention-storage">
        <Table.Thead>
          <Table.Tr>
            <Table.Th>{t("retention.category")}</Table.Th>
            <Table.Th>{t("retention.items")}</Table.Th>
            <Table.Th>{t("retention.files")}</Table.Th>
            <Table.Th>{t("retention.size")}</Table.Th>
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {preview.storage.map((one) => (
            <Table.Tr key={one.category} data-testid="retention-storage-row">
              <Table.Td>{t(`retention.categories.${one.category}`)}</Table.Td>
              <Table.Td>{one.items}</Table.Td>
              <Table.Td>{one.files}</Table.Td>
              <Table.Td>{format.bytes(one.bytes)}</Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
      </Table>
      <Text size="xs" c="dimmed">
        {t("retention.storageNote")}
      </Text>
    </Part>
  );
};

/** One policy's limits; a limit of zero, or none, keeps everything. */
const PolicyView = ({ policy }: Readonly<{ policy: RetentionPolicy }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const limit = (value: number | undefined, shown: (set: number) => string) => (value === undefined || value === 0 ? t("retention.noLimit") : shown(value));
  return (
    <Row testId="retention-policy">
      <Group gap="xs" wrap="wrap">
        <Code dir="ltr">{policy.name}</Code>
        <Badge size="sm" variant="default" tt="none">
          {t(`retention.categories.${policy.category}`)}
        </Badge>
        <Text size="xs" c="dimmed" dir="ltr">
          {policy.scope}
        </Text>
      </Group>
      <Text size="sm">
        {t("retention.maxAge", { value: limit(policy.maxAgeDays, (days) => t("retention.days", { count: days })) })} · {t("retention.maxBytes", { value: limit(policy.maxBytes, format.bytes) })} ·{" "}
        {t("retention.maxCount", { value: limit(policy.maxCount, String) })}
      </Text>
    </Row>
  );
};

/** The policies in force, the order they apply in, and the settings that could not be applied. */
const PoliciesView = ({ preview }: Readonly<{ preview: RetentionPreview }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const { settings } = preview;
  return (
    <Part title={t("retention.policies")}>
      <Text size="sm" data-testid="retention-precedence">
        {t("retention.precedence")}
      </Text>
      {settings.policies.map((policy) => (
        <PolicyView key={policy.name} policy={policy} />
      ))}
      <PatternList title={t("retention.pins")} patterns={settings.pin} testId="retention-pin" />
      <PatternList title={t("retention.exclusions")} patterns={settings.exclude} testId="retention-exclude" />
      {preview.problems.map((problem) => (
        <Alert key={problem} color="orange" variant="light" data-testid="retention-problem">
          {problem}
        </Alert>
      ))}
    </Part>
  );
};

/** One candidate with everything the person weighs before approving it. */
const CandidateView = ({ candidate, where, approved, onApprove }: Readonly<{ candidate: RetentionCandidate; where: Where; approved: boolean; onApprove: (on: boolean) => void }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  return (
    <Row testId="retention-candidate">
      <Checkbox label={t("retention.approve", { path: where(candidate.path) })} checked={approved} onChange={(event) => { onApprove(event.currentTarget.checked); }} />
      <Group gap="xs" wrap="wrap">
        <Badge size="sm" variant="default" tt="none">
          {t(`retention.categories.${candidate.category}`)}
        </Badge>
        <Text size="xs" c="dimmed">
          {t("retention.filesSize", { count: candidate.files, size: format.bytes(candidate.bytes) })}
        </Text>
        {candidate.ageDays !== null && candidate.ageFrom !== null && (
          <Text size="xs" c="dimmed" data-testid="retention-age">
            {t(`retention.age.${candidate.ageFrom}`, { days: t("retention.days", { count: candidate.ageDays }) })}
          </Text>
        )}
      </Group>
      <Text size="sm">
        {t("retention.rule")} <Code dir="ltr">{candidate.rule}</Code>
      </Text>
      <Text size="sm" style={{ overflowWrap: "anywhere" }}>
        {candidate.reason}
      </Text>
      <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }} data-testid="retention-dependencies">
        {candidate.dependencies.length === 0 ? t("retention.noDependencies") : t("retention.dependencies", { paths: candidate.dependencies.map(where).join(", ") })}
      </Text>
      <Stack gap={2} data-testid="retention-tracked">
        <Text size="xs" c={candidate.tracked ? "orange" : "dimmed"}>
          {candidate.tracked ? t("retention.tracked", { repositories: candidate.trackedIn.join(", ") }) : t("retention.untracked")}
        </Text>
        <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
          {candidate.collaborators}
        </Text>
      </Stack>
      <Group gap="xs" wrap="wrap">
        <Badge size="sm" variant="light" color={candidate.exported ? "teal" : "red"} tt="none" data-testid="retention-recoverable">
          {candidate.exported ? t("retention.recoverable") : t("retention.notRecoverable")}
        </Badge>
        {candidate.exportedTo !== null && <PathText path={candidate.exportedTo} />}
      </Group>
    </Row>
  );
};

/** What the preview keeps and why: protections, exclusions, folders it does not read, and links whose target is gone. */
const KeptView = ({ preview, where }: Readonly<{ preview: RetentionPreview; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  return (
    <>
      <Part title={t("retention.protected")}>
        {preview.protected.length === 0 ? (
          <Text size="sm" c="dimmed">
            {t("retention.none")}
          </Text>
        ) : (
          preview.protected.map((one) => (
            <Row key={one.path} testId="retention-protected">
              <Group gap="xs" wrap="wrap">
                <PathText path={where(one.path)} />
                <Badge size="sm" variant="default" tt="none">
                  {t(`retention.categories.${one.category}`)}
                </Badge>
              </Group>
              <Text size="sm">{t(`retention.why.${one.why}`)}</Text>
              {one.detail !== "" && (
                <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
                  {one.detail}
                </Text>
              )}
            </Row>
          ))
        )}
      </Part>
      {preview.excluded.length > 0 && (
        <Part title={t("retention.excluded")}>
          {preview.excluded.map((one) => (
            <Group key={one.path} gap="xs" wrap="wrap" data-testid="retention-excluded">
              <PathText path={where(one.path)} />
              <Text size="xs" c="dimmed">
                {t("retention.byPattern")} <Code dir="ltr">{one.pattern}</Code>
              </Text>
            </Group>
          ))}
        </Part>
      )}
      {preview.skipped.length > 0 && (
        <Part title={t("retention.unread")}>
          <ReasonList items={preview.skipped} where={where} testId="retention-unread" />
        </Part>
      )}
      {preview.missing.length > 0 && (
        <Part title={t("retention.missing")}>
          <Folded items={preview.missing}>
          {(one) => (
            <Row key={`${one.from} ${one.to}`} testId="retention-missing">
              <Group gap="xs" wrap="wrap">
                <PathText path={where(one.from)} />
                <Text size="sm" dir="ltr">
                  →
                </Text>
                <PathText path={where(one.to)} />
              </Group>
              <Text size="sm" c={one.expiredOn === null ? "red" : "dimmed"}>
                {one.expiredOn === null ? t("retention.evidenceMissing") : t("retention.expiredOn", { date: one.expiredOn })}
              </Text>
            </Row>
          )}
          </Folded>
        </Part>
      )}
    </>
  );
};

/** What an apply did: each removal, telling expiry from what was already missing, each skip and failure with why. */
const AppliedView = ({ applied, where }: Readonly<{ applied: RetentionApplied; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const partial = applied.skipped.length > 0 || applied.failed.length > 0;
  return (
    <Alert color={partial ? "orange" : "teal"} variant="light" role="status" data-testid="retention-applied">
      <Stack gap="xs">
        <Text size="sm">{t("retention.removed", { count: applied.removed.length, size: format.bytes(bytesOf(applied.removed)) })}</Text>
        {applied.removed.map((one) => (
          <Group key={one.path} gap="xs" wrap="wrap" data-testid="retention-removed">
            <PathText path={where(one.path)} />
            <Text size="xs" c="dimmed">
              {format.bytes(one.bytes)}
            </Text>
            <Badge size="sm" variant="default" tt="none">
              {one.missing ? t("retention.wasMissing") : t("retention.expired")}
            </Badge>
          </Group>
        ))}
        {partial && <Text size="sm">{t("retention.partial", { count: applied.skipped.length + applied.failed.length })}</Text>}
        <ReasonList items={applied.skipped} where={where} testId="retention-skipped" />
        <ReasonList items={applied.failed.map((one) => ({ path: one.path, reason: one.error }))} where={where} testId="retention-failed" />
      </Stack>
    </Alert>
  );
};

/** A path field and its button, for export and restore. */
const PathAction = ({ label, button, busy, onRun }: Readonly<{ label: string; button: string; busy: boolean; onRun: (path: string) => void }>) => {
  const [path, setPath] = useState("");
  return (
    <Group gap="sm" align="flex-end" wrap="wrap">
      <TextInput label={label} value={path} dir="ltr" onChange={(event) => { setPath(event.currentTarget.value); }} />
      <Button variant="default" loading={busy} disabled={path.trim() === ""} onClick={() => { onRun(path.trim()); }}>
        {button}
      </Button>
    </Group>
  );
};

/** What an export or restore answered: verified or not, what it holds, and what it left with why. */
const ArchiveResult = ({ verified, text, archive, skipped, where, testId }: Readonly<{ verified: boolean; text: string; archive: string; skipped: readonly Reasoned[]; where: Where; testId: string }>) => (
  <Alert color={verified ? "teal" : "red"} variant="light" role="status" data-testid={testId}>
    <Stack gap={4}>
      <Text size="sm">{text}</Text>
      {archive !== "" && <PathText path={archive} />}
      <ReasonList items={skipped} where={where} testId={`${testId}-skipped`} />
    </Stack>
  </Alert>
);

const ExportResult = ({ exported, where }: Readonly<{ exported: RetentionExported; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  return <ArchiveResult verified={exported.verified} text={exported.verified ? t("retention.exported", { count: exported.files }) : t("retention.exportUnverified")} archive={exported.archive} skipped={exported.skipped} where={where} testId="retention-exported" />;
};

const RestoreResult = ({ restored, where }: Readonly<{ restored: RetentionRestored; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  return <ArchiveResult verified={restored.verified} text={restored.verified ? t("retention.restored", { count: restored.files }) : t("retention.restoreUnverified")} archive={restored.archive} skipped={restored.skipped} where={where} testId="retention-restored" />;
};

/**
 * Historical retention: storage by category, what the policies would expire and why, what is kept and why,
 * export and restore, and removing exactly the candidates the person approved from a preview.
 * Looking changes nothing; nothing is ever removed from Git history.
 */
export const Retention = ({ projectId, where }: Readonly<{ projectId: string; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const queryClient = useQueryClient();
  const { click, busy, error } = useClick();
  const preview = useRetentionPreview(projectId);
  const [chosen, setChosen] = useState<readonly string[]>([]);
  const [confirming, setConfirming] = useState(false);
  const [applied, setApplied] = useState<RetentionApplied | null>(null);
  const [exported, setExported] = useState<RetentionExported | null>(null);
  const [restored, setRestored] = useState<RetentionRestored | null>(null);
  const candidates = preview.data?.candidates ?? [];
  const armed = preview.data?.armed ?? null;
  const paths = candidates.map((candidate) => candidate.path);
  const approved = candidates.filter((candidate) => chosen.includes(candidate.path));
  const unrecoverable = approved.filter((candidate) => !candidate.exported).length;
  const refresh = () => queryClient.invalidateQueries({ queryKey: retentionKey(projectId) });

  const project = { type: "string" as const, enum: [projectId], description: "The project's id." };
  const candidatePaths = (description: string) => ({ type: "array", minItems: 1, items: { type: "string", enum: paths }, description });

  useAction(
    () => ({
      descriptor: {
        key: PREVIEW_KEY,
        kind: ACTION_KINDS.read,
        description: "Preview historical retention: storage by category, the policies and their precedence, each candidate with its rule, dependencies, reason, bytes, Git tracking, effect on other clones and recoverability, and what is kept and why. Changes nothing.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: project }, required: ["projectId"], additionalProperties: false },
      },
      run: () => queryClient.query({ queryKey: retentionKey(projectId), queryFn: () => previewRetention(projectId) }),
    }),
    [projectId, queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: APPLY_KEY,
        kind: ACTION_KINDS.write,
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
    [projectId, paths.join("|"), armed, queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: EXPORT_KEY,
        kind: ACTION_KINDS.write,
        description: "Export retention candidates, the named ones or every one, to a compressed archive in a folder outside .nightshift/, with a manifest of SHA-256 digests, verified by reading it back. Removes nothing.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { projectId: project, dir: { type: "string", minLength: 1, description: "The folder the archive is written to." }, paths: candidatePaths("Candidates to export; left out, every candidate.") },
          required: ["projectId", "dir"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const dir = textArgument(args.dir, "dir");
        const answer = await exportRetention(projectId, args.paths === undefined ? { dir } : { dir, approved: namedCandidates(args.paths, candidates).map(approvalOf) });
        setExported(answer);
        await refresh();
        return answer;
      },
    }),
    [projectId, paths.join("|"), queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: RESTORE_KEY,
        kind: ACTION_KINDS.write,
        description: "Restore an exported retention archive into the project, verified against its manifest. A file already there is never overwritten.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: { projectId: project, archive: { type: "string", minLength: 1, description: "The archive an export wrote." } }, required: ["projectId", "archive"], additionalProperties: false },
      },
      run: async (args) => {
        const answer = await restoreRetention(projectId, { archive: textArgument(args.archive, "archive") });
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
    void click(EXPORT_KEY, approved.length === 0 ? { projectId, dir } : { projectId, dir, paths: approved.map((candidate) => candidate.path) });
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
                  {t("retention.armed", { run: armed })}
                </Alert>
              )}
              <StorageView preview={preview.data} />
              <PoliciesView preview={preview.data} />
              <Part title={t("retention.candidates")}>
                <Text size="sm" data-testid="retention-summary">
                  {t("retention.summary", { count: candidates.length, size: format.bytes(bytesOf(candidates)) })}
                </Text>
                <Text size="sm" c="dimmed">
                  {t("retention.gitNote")}
                </Text>
                {candidates.map((candidate) => (
                  <CandidateView
                    key={candidate.path}
                    candidate={candidate}
                    where={where}
                    approved={chosen.includes(candidate.path)}
                    onApprove={(on) => { setChosen((before) => (on ? [...before, candidate.path] : before.filter((path) => path !== candidate.path))); }}
                  />
                ))}
                <Group gap="sm" wrap="wrap">
                  <Button variant="subtle" disabled={candidates.length === 0} onClick={() => { setChosen(paths); }}>
                    {t("retention.approveAll")}
                  </Button>
                  <Button variant="default" loading={preview.isFetching} onClick={() => void preview.refetch()}>
                    {t("refresh")}
                  </Button>
                  <Button color="red" loading={busy === APPLY_KEY} disabled={approved.length === 0 || armed !== null} onClick={() => { setConfirming(true); }}>
                    {t("retention.apply")}
                  </Button>
                </Group>
              </Part>
              <KeptView preview={preview.data} where={where} />
            </Stack>
          )}
        </QueryState>
        <Part title={t("retention.export")}>
          <Text size="sm" c="dimmed">
            {t("retention.exportIntro")}
          </Text>
          <PathAction label={t("retention.exportDir")} button={t("retention.exportButton")} busy={busy === EXPORT_KEY} onRun={exportTo} />
          {exported !== null && <ExportResult exported={exported} where={where} />}
        </Part>
        <Part title={t("retention.restore")}>
          <Text size="sm" c="dimmed">
            {t("retention.restoreIntro")}
          </Text>
          <PathAction label={t("retention.restoreArchive")} button={t("retention.restoreButton")} busy={busy === RESTORE_KEY} onRun={(archive) => { setRestored(null); void click(RESTORE_KEY, { projectId, archive }); }} />
          {restored !== null && <RestoreResult restored={restored} where={where} />}
        </Part>
      </Stack>
      <Modal opened={confirming} onClose={() => { setConfirming(false); }} title={t("retention.confirmTitle", { count: approved.length, size: format.bytes(bytesOf(approved)) })} centered>
        <Stack gap="md">
          <Text size="sm">{t("retention.confirmBody")}</Text>
          {unrecoverable > 0 && (
            <Text size="sm" c="red" data-testid="retention-confirm-unrecoverable">
              {t("retention.confirmUnrecoverable", { count: unrecoverable })}
            </Text>
          )}
          <Group justify="flex-end">
            <Button variant="default" onClick={() => { setConfirming(false); }}>
              {tCommon("actions.cancel")}
            </Button>
            <Button color="red" onClick={apply}>
              {t("retention.confirm")}
            </Button>
          </Group>
        </Stack>
      </Modal>
    </Section>
  );
};
