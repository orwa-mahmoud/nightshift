import type { ColumnInput } from "@adapttable/mantine";
import { DESTINATION_KINDS } from "@contracts/delegation";
import type { OpenFinding } from "@contracts/findings";
import { NAMESPACES } from "@core/constants";
import { Alert, Anchor, Button, Group, Stack, Text } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useNamedRecord } from "@shared/delegation/use-named-record";
import { useFormat } from "@shared/format";
import { Blocks } from "@shared/markdown/Blocks";
import { InlineText } from "@shared/markdown/InlineText";
import { parseBlocks } from "@shared/markdown/parse";
import { projectRunPath, projectTabPath } from "@shared/project-tabs";
import { recordLinks } from "@shared/records/paths";
import type { RecordEntry } from "@shared/records/RecordReader";
import { READER_SURFACES, RecordReader } from "@shared/records/RecordReader";
import { CardTitle } from "@shared/table/CardTitle";
import { CatalogTable } from "@shared/table/CatalogTable";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { IconBug, IconCheck, IconClockPause } from "@tabler/icons-react";
import { useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { useFindings } from "./api";
import { CloseDialog } from "./CloseDialog";
import { FINDING_ACTIONS, useFindingActions } from "./use-finding-actions";

/** Where a finding was made: its run, linked, and the item it names. */
const Place = ({ projectId, finding }: Readonly<{ projectId: string; finding: OpenFinding }>) => {
  const { t } = useTranslation(NAMESPACES.findings);
  return (
    <Text size="xs" c="dimmed" component="div" style={{ position: "relative", zIndex: 1 }}>
      {finding.runId === null ? (
        t("project")
      ) : (
        <Anchor component={Link} to={projectRunPath(projectId, finding.runId)} size="xs" onClick={(event) => { event.stopPropagation(); }}>
          {finding.run}
        </Anchor>
      )}
      {finding.item !== null && <bdi>{` · ${finding.item.title}`}</bdi>}
    </Text>
  );
};

/** Every finding the project's snag logs leave open, in one place: each with its run and item, to close or to keep for later. */
export const FindingsPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.findings);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const query = useFindings(projectId);
  const findings = useMemo(() => query.data?.findings ?? [], [query.data]);
  const [openKey, setOpenKey] = useState<string | null>(null);
  const [closing, setClosing] = useState<OpenFinding | null>(null);
  const [kept, setKept] = useState<string | null>(null);
  const keeping = useActionClick(FINDING_ACTIONS.keep);
  useFindingActions(projectId, findings);
  useNamedRecord((kind, id) => {
    if (kind !== DESTINATION_KINDS.finding || !findings.some((finding) => finding.id === id)) return false;
    setOpenKey(id);
    return true;
  });

  const { send, pending, sent } = keeping;
  const actions = useCallback(
    (finding: OpenFinding) => (
      <Group gap={6} wrap="nowrap" onClick={(event) => { event.stopPropagation(); }}>
        <Button size="xs" variant="light" color="teal" leftSection={<IconCheck size={14} />} onClick={() => { setClosing(finding); }}>
          {t("actions.close")}
        </Button>
        <Button
          size="xs"
          variant="light"
          leftSection={<IconClockPause size={14} />}
          loading={pending && sent?.findingId === finding.id}
          disabled={pending}
          onClick={() => {
            setKept(null);
            send({ projectId, findingId: finding.id }, { onSuccess: (receipt) => { if (receipt.status === "executed") setKept(finding.title); } });
          }}
        >
          {t("actions.keep")}
        </Button>
      </Group>
    ),
    [pending, projectId, send, sent, t],
  );
  const day = useCallback((finding: OpenFinding) => (finding.day === "" ? "" : format.calendarDate(finding.day)), [format]);

  const card = useCallback(
    (finding: OpenFinding) => (
      <Stack gap="xs" data-testid="finding-card">
        <Group gap={8} wrap="nowrap" align="flex-start">
          <IconBug size={18} color="var(--mantine-color-orange-6)" style={{ flex: "none", marginTop: 2 }} />
          <CardTitle fw={600} lineClamp={4}>
            <InlineText text={finding.title} />
          </CardTitle>
        </Group>
        {finding.evidence !== "" && (
          <Text size="sm" c="dimmed" lineClamp={3}>
            <bdi>
              <InlineText text={finding.evidence} />
            </bdi>
          </Text>
        )}
        <Place projectId={projectId} finding={finding} />
        {finding.day !== "" && (
          <Text size="xs" c="dimmed">
            {t("found", { when: day(finding) })}
          </Text>
        )}
        {actions(finding)}
      </Stack>
    ),
    [actions, day, projectId, t],
  );

  const columns = useMemo<ColumnInput<OpenFinding>[]>(
    () => [
      { key: "title", header: t("columns.finding"), sortable: true, accessor: (finding) => <Text size="sm" lineClamp={2} miw={240}><bdi><InlineText text={finding.title} /></bdi></Text> },
      { key: "evidence", header: t("columns.evidence"), accessor: (finding) => <Text size="sm" lineClamp={2}><bdi><InlineText text={finding.evidence} /></bdi></Text> },
      { key: "run", header: t("columns.run"), sortable: true, accessor: (finding) => <Place projectId={projectId} finding={finding} /> },
      { key: "day", header: t("columns.day"), sortable: true, accessor: (finding) => <Text size="sm" style={{ whiteSpace: "nowrap" }}>{day(finding)}</Text> },
      { key: "actions", header: tCommon("columns.actions"), accessor: actions },
    ],
    [actions, day, projectId, t, tCommon],
  );

  const entries = useMemo<readonly RecordEntry[]>(
    () =>
      findings.map((finding) => ({
        key: finding.id,
        title: finding.title,
        filePath: finding.path,
        render: () => (
          <Stack gap="md" data-testid="finding-view">
            <Place projectId={projectId} finding={finding} />
            <Blocks blocks={parseBlocks(finding.evidence === "" ? finding.title : finding.evidence)} context={recordLinks(projectId, finding.path)} />
            {actions(finding)}
          </Stack>
        ),
      })),
    [actions, findings, projectId],
  );

  return (
    <Stack gap="md">
      <Text size="sm" c="dimmed">
        {t("about")}
      </Text>
      {kept !== null && (
        <Alert color="teal" variant="light" role="status" withCloseButton onClose={() => { setKept(null); }}>
          {t("kept")}{" "}
          <Anchor component={Link} to={projectTabPath(projectId, "drafts")} size="sm">
            {t("seeDrafts")}
          </Anchor>
        </Alert>
      )}
      {keeping.problem !== null && (
        <Alert color="red" variant="light" role="alert">
          {keeping.problem}
        </Alert>
      )}
      <QueryState isPending={query.isPending} error={query.error} hasData={query.data !== undefined} onRetry={() => void query.refetch()}>
        {findings.length === 0 ? (
          <StateView state={{ kind: "empty", message: t("empty") }} />
        ) : (
          <CatalogTable<OpenFinding> tableId={`findings-${projectId}`} label={t("table")} rows={findings} rowKey={(finding) => finding.id} onRowClick={(finding) => { setOpenKey(finding.id); }} columns={columns} card={card} />
        )}
      </QueryState>
      <RecordReader projectId={projectId} entries={entries} openKey={openKey} onOpen={setOpenKey} surface={READER_SURFACES.dialog} />
      {closing !== null && <CloseDialog projectId={projectId} finding={closing} onClose={() => { setClosing(null); }} />}
    </Stack>
  );
};
