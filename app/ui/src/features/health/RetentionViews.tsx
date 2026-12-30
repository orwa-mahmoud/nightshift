import { OnwardArrow } from "@shared/ui/reading-arrows";
import type { RetentionApplied, RetentionCandidate, RetentionExported, RetentionPolicy, RetentionPreview, RetentionRestored, RetentionSkipped } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { isWholePath } from "@core/home";
import { Alert, Badge, Button, Checkbox, Code, Group, Stack, Table, Text, TextInput } from "@mantine/core";
import { useFormat } from "@shared/format";
import { useLeftReason, useLeftReasons } from "@shared/records/left-reason";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { freedBy } from "@shared/freed";
import { Folded } from "@shared/ui/Folded";
import { SortHead } from "@shared/table/SortHead";
import { useRowOrder } from "@shared/table/use-row-order";
import { ListRow, WrappedPath } from "@shared/ui/listed";
import { Part, type Where } from "@shared/ui/parts";
import { rulePartsOf, useRetentionWords } from "./retention-words";

/** Paths with the reason each was left, or nothing when none was. */
const ReasonList = ({ items, where, testId }: Readonly<{ items: readonly RetentionSkipped[]; where: Where; testId: string }>) => {
  const reasonOf = useLeftReason();
  return items.map((one) => (
    <Stack key={one.path} gap={2} data-testid={testId}>
      <WrappedPath path={where(one.path)} />
      <Text size="xs" c="orange" style={{ overflowWrap: "anywhere" }}>
        {reasonOf(one.words, one.reason)}
      </Text>
    </Stack>
  ));
};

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

/** Actual storage, for each category that holds something. */
export const StorageView = ({ preview }: Readonly<{ preview: RetentionPreview }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const held = preview.storage.filter((one) => one.files > 0);
  const { rows, head } = useRowOrder(held, {
    category: (one) => t(`retention.categories.${one.category}`),
    items: (one) => one.items,
    files: (one) => one.files,
    size: (one) => one.bytes,
  });
  if (held.length === 0) return null;
  return (
    <Part title={t("retention.storage")}>
      <Table.ScrollContainer minWidth={360}>
        <Table data-testid="retention-storage">
          <Table.Thead>
            <Table.Tr>
              {(["category", "items", "files", "size"] as const).map((column) => (
                <SortHead key={column} head={head(column)}>{t(`retention.${column}`)}</SortHead>
              ))}
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {rows.map((one) => (
              <Table.Tr key={one.category} data-testid="retention-storage-row">
                <Table.Td>{t(`retention.categories.${one.category}`)}</Table.Td>
                <Table.Td>{format.compact(one.items)}</Table.Td>
                <Table.Td>{format.compact(one.files)}</Table.Td>
                <Table.Td>{format.bytes(one.bytes)}</Table.Td>
              </Table.Tr>
            ))}
          </Table.Tbody>
        </Table>
      </Table.ScrollContainer>
      <Text size="xs" c="dimmed">
        {t("retention.storageNote")}
      </Text>
    </Part>
  );
};

/** The scope of a policy that covers its whole category. */
const WHOLE_CATEGORY = "*";

/** One policy's limits; a limit of zero, or none, keeps everything. */
const PolicyView = ({ policy }: Readonly<{ policy: RetentionPolicy }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const { policyName } = useRetentionWords();
  const limit = (value: number | undefined, shown: (set: number) => string) => (value === undefined || value === 0 ? t("retention.noLimit") : shown(value));
  return (
    <ListRow testId="retention-policy">
      <Group gap="xs" wrap="wrap">
        <Text size="sm" fw={500}>
          {policyName(policy.name)}
        </Text>
        <Badge size="sm" variant="default" tt="none">
          {t(`retention.categories.${policy.category}`)}
        </Badge>
        {policy.scope !== WHOLE_CATEGORY && <Code dir="ltr">{policy.scope}</Code>}
      </Group>
      <Text size="sm">
        {t("retention.maxAge", { value: limit(policy.maxAgeDays, (days) => t("retention.days", { count: days })) })} · {t("retention.maxBytes", { value: limit(policy.maxBytes, format.bytes) })} ·{" "}
        {t("retention.maxCount", { value: limit(policy.maxCount, format.number) })}
      </Text>
    </ListRow>
  );
};

/** The policies in force, the order they apply in, and the settings that could not be applied. */
export const PoliciesView = ({ preview }: Readonly<{ preview: RetentionPreview }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const reasonOf = useLeftReason();
  const { settings } = preview;
  const problems = preview.problems.map((problem, at) => {
    const words = preview.problemWords[at];
    return words === undefined ? problem : reasonOf(words, problem);
  });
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
      {problems.map((problem) => (
        <Alert key={problem} color="orange" variant="light" data-testid="retention-problem">
          {problem}
        </Alert>
      ))}
    </Part>
  );
};

/** One candidate with everything the person weighs before approving it. */
export const CandidateView = ({ candidate, where, approved, onApprove }: Readonly<{ candidate: RetentionCandidate; where: Where; approved: boolean; onApprove: (on: boolean) => void }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const { ruleText } = useRetentionWords();
  const reasonsOf = useLeftReasons();
  const rules = rulePartsOf(candidate.rule);
  return (
    <ListRow testId="retention-candidate">
      <Checkbox label={t("retention.approve", { path: leftToRight(where(candidate.path)) })} checked={approved} onChange={(event) => { onApprove(event.currentTarget.checked); }} />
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
      {rules === null ? (
        <>
          <Text size="sm">
            {t("retention.rule")} <Code dir="ltr">{candidate.rule}</Code>
          </Text>
          {reasonsOf(candidate.reasonWords, candidate.reason).map((reason) => (
            <Text key={reason} size="sm" style={{ overflowWrap: "anywhere" }} data-testid="retention-reason">
              {reason}
            </Text>
          ))}
        </>
      ) : (
        rules.map((part) => (
          <Text key={`${part.policy} ${part.limit}`} size="sm" data-testid="retention-rule">
            {ruleText(part)}
          </Text>
        ))
      )}
      <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }} data-testid="retention-dependencies">
        {candidate.dependencies.length === 0 ? t("retention.noDependencies") : t("retention.dependencies", { paths: format.list(candidate.dependencies.map((path) => leftToRight(where(path)))) })}
      </Text>
      <Stack gap={2} data-testid="retention-tracked">
        {reasonsOf(candidate.collaboratorWords, candidate.collaborators).map((held) => (
          <Text key={held} size="xs" c={candidate.tracked ? "orange" : "dimmed"} style={{ overflowWrap: "anywhere" }}>
            {held}
          </Text>
        ))}
      </Stack>
      <Group gap="xs" wrap="wrap">
        <Badge size="sm" variant="light" color={candidate.exported ? "teal" : "red"} tt="none" data-testid="retention-recoverable">
          {candidate.exported ? t("retention.recoverable") : t("retention.notRecoverable")}
        </Badge>
        {candidate.exportedTo !== null && <WrappedPath path={candidate.exportedTo} />}
      </Group>
    </ListRow>
  );
};

/** What the preview keeps and why: protections, exclusions, folders it does not read, and links whose target is gone. */
export const KeptView = ({ preview, where }: Readonly<{ preview: RetentionPreview; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const reasonOf = useLeftReason();
  return (
    <>
      <Part title={t("retention.protected")}>
        {preview.protected.length === 0 ? (
          <Text size="sm" c="dimmed">
            {t("retention.none")}
          </Text>
        ) : (
          preview.protected.map((one) => (
            <ListRow key={one.path} testId="retention-protected">
              <Group gap="xs" wrap="wrap">
                <WrappedPath path={where(one.path)} />
                <Badge size="sm" variant="default" tt="none">
                  {t(`retention.categories.${one.category}`)}
                </Badge>
              </Group>
              <Text size="sm">{t(`retention.why.${one.why}`)}</Text>
              {one.detail !== "" && (
                <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
                  {reasonOf(one.words, one.detail)}
                </Text>
              )}
            </ListRow>
          ))
        )}
      </Part>
      {preview.excluded.length > 0 && (
        <Part title={t("retention.excluded")}>
          {preview.excluded.map((one) => (
            <Group key={one.path} gap="xs" wrap="wrap" data-testid="retention-excluded">
              <WrappedPath path={where(one.path)} />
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
            <ListRow key={`${one.from} ${one.to}`} testId="retention-missing">
              <Group gap="xs" wrap="wrap">
                <WrappedPath path={where(one.from)} />
                <OnwardArrow size={16} />
                <WrappedPath path={where(one.to)} />
              </Group>
              <Text size="sm" c={one.expiredOn === null ? "red" : "dimmed"}>
                {one.expiredOn === null ? t("retention.evidenceMissing") : t("retention.expiredOn", { date: format.span(one.expiredOn) })}
              </Text>
            </ListRow>
          )}
          </Folded>
        </Part>
      )}
    </>
  );
};

/** What an apply did: each removal, telling expiry from what was already missing, each skip and failure with why. */
export const AppliedView = ({ applied, where }: Readonly<{ applied: RetentionApplied; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const partial = applied.skipped.length > 0 || applied.failed.length > 0;
  return (
    <Alert color={partial ? "orange" : "teal"} variant="light" role="status" data-testid="retention-applied">
      <Stack gap="xs">
        <Text size="sm">{t("retention.removed", { count: applied.removed.length, size: format.freed(freedBy(applied.removed)) })}</Text>
        {applied.removed.map((one) => (
          <Group key={one.path} gap="xs" wrap="wrap" data-testid="retention-removed">
            <WrappedPath path={where(one.path)} />
            <Text size="xs" c="dimmed">
              {format.freed(one.freed)}
            </Text>
            <Badge size="sm" variant="default" tt="none">
              {one.missing ? t("retention.wasMissing") : t("retention.expired")}
            </Badge>
          </Group>
        ))}
        {partial && <Text size="sm">{t("retention.partial", { count: applied.skipped.length + applied.failed.length })}</Text>}
        <ReasonList items={applied.skipped} where={where} testId="retention-skipped" />
        <ReasonList items={applied.failed.map((one) => ({ path: one.path, reason: one.error, words: one.words }))} where={where} testId="retention-failed" />
      </Stack>
    </Alert>
  );
};

/** The widest a field for a path grows. */
const PATH_FIELD = 480;

/** A path field and its button, for export and restore; a path that does not say where it starts is told beside the field. */
export const PathAction = ({ label, hint, button, busy, onRun }: Readonly<{ label: string; hint: string; button: string; busy: boolean; onRun: (path: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const [typed, setTyped] = useState("");
  const path = typed.trim();
  const isWhole = isWholePath(path);
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        if (isWhole && !busy) onRun(path);
      }}
    >
      <Stack gap="xs" align="flex-start">
        <TextInput label={label} description={hint} required w="100%" maw={PATH_FIELD} value={typed} dir="ltr" error={path === "" || isWhole ? null : t("retention.wholePath")} onChange={(event) => { setTyped(event.currentTarget.value); }} />
        <Button type="submit" variant="default" loading={busy} disabled={!isWhole}>
          {button}
        </Button>
      </Stack>
    </form>
  );
};

/** What an export or restore answered: verified or not, what it holds, and what it left with why. */
const ArchiveResult = ({ verified, text, archive, skipped, where, testId }: Readonly<{ verified: boolean; text: string; archive: string; skipped: readonly RetentionSkipped[]; where: Where; testId: string }>) => (
  <Alert color={verified ? "teal" : "red"} variant="light" role="status" data-testid={testId}>
    <Stack gap={4}>
      <Text size="sm">{text}</Text>
      {archive !== "" && <WrappedPath path={archive} />}
      <ReasonList items={skipped} where={where} testId={`${testId}-skipped`} />
    </Stack>
  </Alert>
);

export const ExportResult = ({ exported, where }: Readonly<{ exported: RetentionExported; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  return <ArchiveResult verified={exported.verified} text={exported.verified ? t("retention.exported", { count: exported.files }) : t("retention.exportUnverified")} archive={exported.archive} skipped={exported.skipped} where={where} testId="retention-exported" />;
};

export const RestoreResult = ({ restored, where }: Readonly<{ restored: RetentionRestored; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  return <ArchiveResult verified={restored.verified} text={restored.verified ? t("retention.restored", { count: restored.files }) : t("retention.restoreUnverified")} archive={restored.archive} skipped={restored.skipped} where={where} testId="retention-restored" />;
};
