import type { ColumnInput } from "@adapttable/mantine";
import { DESTINATION_KINDS } from "@contracts/delegation";
import type { FindingDisposition, OpenFinding } from "@contracts/findings";
import { NAMESPACES } from "@core/constants";
import { toggled } from "@core/lists";
import { Alert, Anchor, Button, Checkbox, Group, Stack, Text } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { NamedRecordGone } from "@shared/delegation/NamedRecordGone";
import { NAMED, useNamedRecord } from "@shared/delegation/use-named-record";
import { useFormat } from "@shared/format";
import { Blocks } from "@shared/markdown/Blocks";
import { InlineText } from "@shared/markdown/InlineText";
import { parseBlocks } from "@shared/markdown/parse";
import { projectShiftPath, projectTabPath } from "@shared/project-tabs";
import { recordLinks } from "@shared/records/paths";
import type { RecordEntry } from "@shared/records/RecordReader";
import { READER_SURFACES, RecordReader } from "@shared/records/RecordReader";
import { CardTitle } from "@shared/table/CardTitle";
import { CatalogTable } from "@shared/table/CatalogTable";
import { lineCell, wordsCell } from "@shared/table/cells";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { IconBug, IconCheck, IconClockPause } from "@tabler/icons-react";
import { useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { useFindings } from "./api";
import { CloseDialog } from "./CloseDialog";
import { FINDING_ACTIONS } from "./FindingActions";

/** Where a finding was made: its shift, linked, and the item it names. */
const Place = ({ projectId, finding }: Readonly<{ projectId: string; finding: OpenFinding }>) => {
  const { t } = useTranslation(NAMESPACES.findings);
  return (
    <Text size="xs" c="dimmed" component="div" style={{ position: "relative", zIndex: 1 }}>
      {finding.shiftId === null ? (
        t("project")
      ) : (
        <Anchor component={Link} to={projectShiftPath(projectId, finding.shiftId)} size="xs" onClick={(event) => { event.stopPropagation(); }}>
          {finding.shift}
        </Anchor>
      )}
      {finding.item !== null && <bdi>{` · ${finding.item.title}`}</bdi>}
    </Text>
  );
};

const titleCell = wordsCell((finding: OpenFinding) => finding.title, 240);
const evidenceCell = wordsCell((finding: OpenFinding) => finding.evidence);
const placeCell = (projectId: string) => (finding: OpenFinding) => <Place projectId={projectId} finding={finding} />;

/** Every finding the project's snag logs leave open, in one place: each with its run and item, to close or to keep for later. */
export const FindingsPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.findings);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const query = useFindings(projectId);
  const findings = useMemo(() => query.data?.findings ?? [], [query.data]);
  const [openKey, setOpenKey] = useState<string | null>(null);
  const [closing, setClosing] = useState<readonly OpenFinding[]>([]);
  const [chosen, setChosen] = useState<readonly string[]>([]);
  const picked = chosen.flatMap((id) => findings.find((finding) => finding.id === id) ?? []);
  /** How many were just kept for later; zero says nothing. */
  const [kept, setKept] = useState(0);
  /** What was just closed: how many, and what became of them. */
  const [closed, setClosed] = useState<{ readonly number: number; readonly as: FindingDisposition } | null>(null);
  const keeping = useActionClick(FINDING_ACTIONS.keepMany);
  const letGo = useNamedRecord((kind, id) => {
    if (kind !== DESTINATION_KINDS.finding) return NAMED.unread;
    if (!findings.some((finding) => finding.id === id)) return query.isSuccess && !query.isFetching ? NAMED.gone : NAMED.unread;
    setOpenKey(id);
    return NAMED.opened;
  });

  /** Closes the reader once the finding it shows left the list, so the line that says where it went is in view. */
  const closeReader = useCallback((ids: readonly string[]) => { setOpenKey((now) => (now !== null && ids.includes(now) ? null : now)); }, []);
  const { send, pending, sent, problem } = keeping;
  const keep = useCallback(
    (ids: readonly string[]) => {
      setKept(0);
      setClosed(null);
      send({ projectId, findingIds: ids }, {
        onSuccess: (receipt) => {
          if (receipt.status !== "executed") return;
          setKept(ids.length);
          closeReader(ids);
        },
      });
    },
    [closeReader, projectId, send],
  );
  /** The one whose own button was pressed last; null when several were kept together. */
  const sentIds = Array.isArray(sent?.findingIds) ? (sent.findingIds as readonly string[]) : [];
  const sentOne = sentIds.length === 1 ? sentIds[0] : null;
  const keepingOne = pending ? sentOne : null;
  const pick = useCallback(
    (finding: OpenFinding) => (
      <Checkbox size="sm" aria-label={t("pick.one", { title: finding.title })} checked={chosen.includes(finding.id)} onClick={(event) => { event.stopPropagation(); }} onChange={(event) => { const on = event.currentTarget.checked; setChosen((now) => toggled(now, finding.id, on)); }} />
    ),
    [chosen, t],
  );
  const actions = useCallback(
    (finding: OpenFinding) => (
      <Group gap={6} wrap="nowrap" onClick={(event) => { event.stopPropagation(); }}>
        <Button size="xs" variant="light" color="teal" leftSection={<IconCheck size={14} />} onClick={() => { setClosing([finding]); }}>
          {t("actions.close")}
        </Button>
        <Button
          size="xs"
          variant="light"
          leftSection={<IconClockPause size={14} />}
          loading={keepingOne === finding.id}
          disabled={pending}
          onClick={() => { keep([finding.id]); }}
        >
          {t("actions.keep")}
        </Button>
      </Group>
    ),
    [keep, keepingOne, pending, t],
  );
  const day = useCallback((finding: OpenFinding) => (finding.day === "" ? "" : format.calendarDate(finding.day)), [format]);

  const card = useCallback(
    (finding: OpenFinding) => (
      <Stack gap="xs" data-testid="finding-card">
        <Group gap={8} wrap="nowrap" align="flex-start">
          <IconBug size={18} color="var(--mantine-color-orange-6)" style={{ flex: "none", marginTop: 2 }} />
          <CardTitle fw={600} lineClamp={4} style={{ flex: 1, minWidth: 0 }}>
            <InlineText text={finding.title} />
          </CardTitle>
          {pick(finding)}
        </Group>
        {finding.evidence !== "" && (
          <Text size="sm" c="dimmed" lineClamp={3}>
            <InlineText text={finding.evidence} />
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
    [actions, day, pick, projectId, t],
  );

  const columns = useMemo<ColumnInput<OpenFinding>[]>(
    () => [
      { key: "pick", header: t("columns.pick"), accessor: pick },
      { key: "title", header: t("columns.finding"), sortable: true, accessor: titleCell },
      { key: "evidence", header: t("columns.evidence"), accessor: evidenceCell },
      { key: "shift", header: t("columns.shift"), sortable: true, accessor: placeCell(projectId) },
      { key: "day", header: t("columns.day"), sortable: true, accessor: lineCell(day) },
      { key: "actions", header: tCommon("columns.actions"), accessor: actions },
    ],
    [actions, day, pick, projectId, t, tCommon],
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
            {finding.id === sentOne && problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
          </Stack>
        ),
      })),
    [actions, findings, problem, projectId, sentOne],
  );

  return (
    <Stack gap="md">
      <NamedRecordGone letGo={letGo} />
      <Group justify="space-between" gap="xs" mih={32}>
        <Text size="sm" c="dimmed">
          {t("about")}
        </Text>
        {picked.length > 0 && (
          <Group gap="xs" data-testid="picked">
            <Text size="sm">{t("pick.count", { number: picked.length })}</Text>
            <Button size="compact-sm" variant="subtle" onClick={() => { setChosen([]); }}>
              {t("pick.clear")}
            </Button>
            <Button size="compact-sm" variant="light" leftSection={<IconClockPause size={14} />} loading={pending} onClick={() => { keep(picked.map((finding) => finding.id)); }}>
              {t("actions.keep")}
            </Button>
            <Button size="compact-sm" color="teal" leftSection={<IconCheck size={14} />} onClick={() => { setClosing(picked); }}>
              {t("actions.close")}
            </Button>
          </Group>
        )}
      </Group>
      {kept > 0 && (
        <Alert color="teal" variant="light" role="status" withCloseButton onClose={() => { setKept(0); }}>
          {kept === 1 ? t("kept") : t("keptMany", { number: kept })}{" "}
          <Anchor component={Link} to={projectTabPath(projectId, "drafts")} size="sm">
            {t("seeDrafts")}
          </Anchor>
        </Alert>
      )}
      {closed !== null && (
        <Alert color="teal" variant="light" role="status" withCloseButton onClose={() => { setClosed(null); }}>
          {t(closed.number === 1 ? "closed" : "closedMany", { number: closed.number, as: t(`disposition.${closed.as}`) })}
        </Alert>
      )}
      {problem !== null && (
        <Alert color="red" variant="light" role="alert">
          {problem}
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
      {closing.length > 0 && (
        <CloseDialog
          projectId={projectId}
          findings={closing}
          open={findings}
          onClose={() => { setClosing([]); }}
          onDone={(as) => {
            setKept(0);
            setClosed({ number: closing.length, as });
            closeReader(closing.map((finding) => finding.id));
          }}
        />
      )}
    </Stack>
  );
};
