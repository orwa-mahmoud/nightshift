import { useListColumns } from "@shared/table/list-columns";
import type { ColumnInput } from "@adapttable/mantine";
import { DESTINATION_KINDS } from "@contracts/delegation";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import type { FindingDisposition } from "@contracts/findings";
import { NAMESPACES } from "@core/constants";
import { toggled } from "@core/lists";
import { Alert, Anchor, Button, Checkbox, Group, Stack, Text } from "@mantine/core";
import { useActionClicks } from "@shared/catalog/use-action-click";
import { NamedRecordGone } from "@shared/delegation/NamedRecordGone";
import { NAMED, useNamedRecord } from "@shared/delegation/use-named-record";
import { useFormat } from "@shared/format";
import { Blocks } from "@shared/markdown/Blocks";
import { parseBlocks, plainWords } from "@shared/markdown/parse";
import { projectTabPath } from "@shared/project-tabs";
import { recordLinks } from "@shared/records/paths";
import type { RecordEntry } from "@shared/records/RecordReader";
import { READER_SURFACES, RecordReader } from "@shared/records/RecordReader";
import { CatalogTable } from "@shared/table/CatalogTable";
import { lineCell, nameCell, wordsCell } from "@shared/table/cells";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { IconCheck, IconClockPause, IconBug } from "@tabler/icons-react";
import { useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { byProject, findingKey, type ProjectFinding, useFindingsOf } from "./api";
import { CloseDialog } from "./CloseDialog";
import { FINDING_ACTIONS } from "./FindingActions";
import { FindingButtons, FindingCard, FindingPlace } from "./FindingCard";
import { InOldLog } from "./InOldLog";

const titleCell = nameCell((finding: ProjectFinding) => finding.title, 240);
const evidenceCell = wordsCell((finding: ProjectFinding) => finding.evidence);
const placeCell = (finding: ProjectFinding) => <FindingPlace finding={finding} />;

/** The file that lists the findings of an inbox; in records nobody migrated yet it holds them itself. */
const FINDING_LOG = "/snag-log.md";

/** Every finding the snag logs of one project leave open or, with none named, of every project: each with its shift and item, to close or to keep for later. */
export const FindingsPanel = ({ projectId }: Readonly<{ projectId?: string }>) => {
  const showProject = projectId === undefined;
  const { t } = useTranslation(NAMESPACES.findings);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const query = useFindingsOf(projectId);
  const { findings } = query;
  const [openKey, setOpenKey] = useState<string | null>(null);
  const [closing, setClosing] = useState<readonly ProjectFinding[]>([]);
  const [chosen, setChosen] = useState<readonly string[]>([]);
  const picked = chosen.flatMap((key) => findings.find((finding) => findingKey(finding) === key) ?? []);
  /** What was just kept for later; none says nothing. */
  const [kept, setKept] = useState<readonly ProjectFinding[]>([]);
  /** What was just closed: how many, and what became of them. */
  const [closed, setClosed] = useState<{ readonly number: number; readonly as: FindingDisposition } | null>(null);
  const keeping = useActionClicks(FINDING_ACTIONS.keepMany);
  const letGo = useNamedRecord((kind, id) => {
    if (kind !== DESTINATION_KINDS.finding) return NAMED.unread;
    const named = findings.find((finding) => finding.id === id);
    if (named === undefined) return query.isRead ? NAMED.gone : NAMED.unread;
    setOpenKey(findingKey(named));
    return NAMED.opened;
  });

  /** Closes the reader once the finding it shows left the list, so the line that says where it went is in view. */
  const closeReader = useCallback((gone: readonly ProjectFinding[]) => { setOpenKey((now) => (gone.some((finding) => findingKey(finding) === now) ? null : now)); }, []);
  const { send, pending, sent, problem } = keeping;
  const keep = useCallback(
    (these: readonly ProjectFinding[]) => {
      setKept([]);
      setClosed(null);
      const [first, ...rest] = byProject(these);
      if (first === undefined) return;
      send([first, ...rest], {
        onSuccess: (receipt) => {
          if (receipt.status !== RECEIPT_STATUSES.executed) return;
          setKept(these);
          closeReader(these);
        },
      });
    },
    [closeReader, send],
  );
  /** The one whose own button was pressed last; null when several were kept together. */
  const sentKeys = (sent as ReturnType<typeof byProject> | undefined)?.flatMap((asked) => asked.findingIds.map((id) => `${asked.projectId}/${id}`)) ?? [];
  const sentOne = sentKeys.length === 1 ? sentKeys[0] : null;
  const keepingOne = pending ? sentOne : null;
  const pick = useCallback(
    (finding: ProjectFinding) => (
      <Checkbox size="sm" aria-label={t("pick.one", { title: plainWords(finding.title) })} checked={chosen.includes(findingKey(finding))} onClick={(event) => { event.stopPropagation(); }} onChange={(event) => { const on = event.currentTarget.checked; setChosen((now) => toggled(now, findingKey(finding), on)); }} />
    ),
    [chosen, t],
  );
  const actions = useCallback(
    (finding: ProjectFinding) => <FindingButtons keeping={keepingOne === findingKey(finding)} blocked={pending} onClose={() => { setClosing([finding]); }} onKeep={() => { keep([finding]); }} />,
    [keep, keepingOne, pending],
  );
  const day = useCallback((finding: ProjectFinding) => (finding.day === "" ? "" : format.calendarDate(finding.day)), [format]);

  const card = useCallback((finding: ProjectFinding) => <FindingCard showProject={showProject} finding={finding} pick={pick(finding)} actions={actions(finding)} />, [actions, pick, showProject]);

  const shared = useListColumns();
  const columns = useMemo<ColumnInput<ProjectFinding>[]>(
    () => [
      { key: "pick", header: t("columns.pick"), accessor: pick },
      { key: "title", header: shared.name, sortable: true, accessor: titleCell },
      { key: "evidence", header: t("columns.evidence"), sortable: true, sortValue: (finding) => finding.evidence || null, accessor: evidenceCell },
      ...(showProject ? [{ key: "project", header: t("columns.project"), sortable: true, sortValue: (finding: ProjectFinding) => finding.projectName, accessor: ({ projectName }: ProjectFinding) => projectName }] : []),
      { key: "shift", header: t("columns.shift"), sortable: true, accessor: placeCell },
      shared.created({ at: (finding) => finding.day, cell: lineCell(day) }),
      { key: "actions", header: tCommon("columns.actions"), accessor: actions },
    ],
    [actions, day, pick, shared, showProject, t, tCommon],
  );

  const entries = useMemo<readonly RecordEntry[]>(
    () =>
      findings.map((finding) => ({
        key: findingKey(finding),
        title: finding.title,
        filePath: finding.path,
        render: () => (
          <Stack gap="md" data-testid="finding-view">
            <FindingPlace finding={finding} showProject={showProject} />
            <Blocks blocks={parseBlocks(finding.evidence === "" ? finding.title : finding.evidence)} context={recordLinks(finding.projectId, finding.path)} />
            {actions(finding)}
            {findingKey(finding) === sentOne && problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
          </Stack>
        ),
      })),
    [actions, findings, problem, sentOne, showProject],
  );

  const openOne = findings.find((finding) => findingKey(finding) === openKey);
  const [firstKept] = kept;
  return (
    <Stack gap="md">
      <NamedRecordGone letGo={letGo} />
      {picked.length > 0 && (
        <Group gap="xs" justify="flex-end" data-testid="picked">
          <Text size="sm">{t("pick.count", { number: picked.length })}</Text>
          <Button size="compact-sm" variant="subtle" onClick={() => { setChosen([]); }}>
            {t("pick.clear")}
          </Button>
          <Button size="compact-sm" variant="light" leftSection={<IconClockPause size={14} />} loading={pending} onClick={() => { keep(picked); }}>
            {t("actions.keep")}
          </Button>
          <Button size="compact-sm" color="teal" leftSection={<IconCheck size={14} />} onClick={() => { setClosing(picked); }}>
            {t("actions.close")}
          </Button>
        </Group>
      )}
      {firstKept !== undefined && (
        <Alert color="teal" variant="light" role="status" withCloseButton onClose={() => { setKept([]); }}>
          {kept.length === 1 ? t("kept") : t("keptMany", { number: kept.length })}{" "}
          {kept.every((finding) => finding.projectId === firstKept.projectId) && (
            <Anchor component={Link} to={projectTabPath(firstKept.projectId, "drafts")} size="sm">
              {t("seeDrafts")}
            </Anchor>
          )}
        </Alert>
      )}
      {closed !== null && (
        <Alert color="teal" variant="light" role="status" withCloseButton onClose={() => { setClosed(null); }}>
          {t(closed.number === 1 ? "closed" : "closedMany", { number: closed.number, as: t(`disposition.${closed.as}`) })}
        </Alert>
      )}
      {projectId !== undefined && findings.some((finding) => finding.path.endsWith(FINDING_LOG)) && <InOldLog projectId={projectId} />}
      {problem !== null && (
        <Alert color="red" variant="light" role="alert">
          {problem}
        </Alert>
      )}
      {query.unread.length > 0 && <StateView state={{ kind: "failed", message: t("unread", { names: format.list(query.unread) }), onRetry: query.refetch }} />}
      <QueryState isPending={query.isPending} error={query.error} hasData={query.hasData} onRetry={query.refetch}>
        {findings.length === 0 ? (
          <StateView state={{ kind: "empty", icon: IconBug, title: t("emptyTitle"), message: t("empty") }} />
        ) : (
          <CatalogTable<ProjectFinding> tableId={`findings-${projectId ?? "all"}`} label={t("table")} rows={findings} rowKey={findingKey} onRowClick={(finding) => { setOpenKey(findingKey(finding)); }} columns={columns} card={card} choosing={{ all: findings.map(findingKey), chosen, onChange: setChosen }} />
        )}
      </QueryState>
      <RecordReader projectId={openOne?.projectId ?? null} entries={entries} openKey={openKey} onOpen={setOpenKey} surface={READER_SURFACES.dialog} />
      {closing.length > 0 && (
        <CloseDialog
          findings={closing}
          open={findings}
          onClose={() => { setClosing([]); }}
          onDone={(as) => {
            setKept([]);
            setClosed({ number: closing.length, as });
            closeReader(closing);
          }}
        />
      )}
    </Stack>
  );
};
