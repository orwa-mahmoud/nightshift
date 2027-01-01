import type { ColumnInput } from "@adapttable/mantine";
import type { AgentSession, SessionAgent } from "@contracts/agent-sessions";
import { NAMESPACES } from "@core/constants";
import { Box, Group, Stack, Text } from "@mantine/core";
import { HostMark } from "@shared/agents/HostMark";
import { useHostName } from "@shared/agents/use-host-name";
import { usePathInWords } from "@shared/projects/use-shown-path";
import { CardTitle } from "@shared/table/CardTitle";
import { CatalogTable } from "@shared/table/CatalogTable";
import { lineCell, momentCell, NAME_WIDTH, wordsCell } from "@shared/table/cells";
import { useListColumns } from "@shared/table/list-columns";
import { SORT_DESCENDING } from "@shared/table/row-order";
import type { StartOrder } from "@shared/table/use-table-address";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { type ReactNode, useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSessionAlert } from "../alerts/alert-link";
import { OfAlert } from "../alerts/Alerts";
import { useAlertSessions } from "../alerts/api";
import { useAgentSessions } from "./api";
import { AGENT_COLUMN } from "./list-search";
import { SessionDialog } from "./SessionDialog";
import { FolderMark, PointerLinks, RunningMark } from "./SessionMarks";
import { FOLDERS, folderOf, POINTED, pointedOf, RUNNING, runningOf, sessionKey } from "./sessions";
import { useTakingOut } from "./TakingOut";
import { useSessionWords } from "./words";

const SIZE_COLUMN = "bytes";
const USED_COLUMN = "usedAt";
/** The columns a sort starts with the highest of: the largest, and the last used. */
const HIGHEST_FIRST: readonly string[] = [SIZE_COLUMN, USED_COLUMN];

/** How many of what points to a session a row names; the session itself names them all. */
const NAMED = 2;
/** The most room their names take in the table, in pixels; a longer one is cut. */
const POINTERS_WIDTH = 260;

const AgentCell = ({ agent }: Readonly<{ agent: string }>) => {
  const nameOf = useHostName();
  return (
    <Group gap={6} wrap="nowrap">
      <HostMark host={agent} />
      <Text size="sm" style={{ whiteSpace: "nowrap" }}>{nameOf(agent)}</Text>
    </Group>
  );
};

const ProjectCell = ({ session }: Readonly<{ session: AgentSession }>) => {
  const words = useSessionWords();
  return (
    <Stack gap={2} align="flex-start">
      <Text size="sm" style={{ overflowWrap: "anywhere" }} {...(session.project === null ? { c: "dimmed" } : {})}><bdi>{words.project(session)}</bdi></Text>
      <FolderMark session={session} />
    </Stack>
  );
};

const SessionCard = ({ session, pick }: Readonly<{ session: AgentSession; pick: ReactNode }>) => {
  const words = useSessionWords();
  return (
    <Stack gap="xs" data-testid="agent-session">
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <CardTitle fw={600} lineClamp={2}>{words.title(session)}</CardTitle>
        <Group gap="sm" wrap="nowrap" style={{ flex: "none" }}>
          <Text fw={600}>{words.size(session)}</Text>
          {pick}
        </Group>
      </Group>
      <Group gap="xs">
        <AgentCell agent={session.agent} />
        <RunningMark session={session} />
        <FolderMark session={session} />
      </Group>
      <Text size="xs" c="dimmed"><bdi>{words.project(session)}</bdi>{" · "}{words.used(session)}</Text>
      <PointerLinks pointers={session.pointers} most={NAMED} />
    </Stack>
  );
};

const agentCell = ({ agent }: AgentSession) => <AgentCell agent={agent} />;
const projectCell = (session: AgentSession) => <ProjectCell session={session} />;
const runningCell = (session: AgentSession) => <RunningMark session={session} />;
const pointersCell = ({ pointers }: AgentSession) => <Box maw={POINTERS_WIDTH}><PointerLinks pointers={pointers} most={NAMED} /></Box>;

/**
 * The projects to filter by, by name, and by path where several bear one name. Those in the system's
 * temporary folder are left to the filter of folders: there are many, and none has a name to look for.
 */
const projectOptions = (sessions: readonly AgentSession[], pathInWords: (path: string) => string) => {
  const projects = [...new Map(sessions.flatMap(({ project }) => (project === null || project.temporary ? [] : [[project.path, project.name]]))).entries()];
  const names = projects.map(([, name]) => name);
  return projects
    .map(([path, name]) => ({ value: path, label: names.indexOf(name) !== names.lastIndexOf(name) ? `${name} · ${pathInWords(path)}` : name }))
    .sort((left, right) => left.label.localeCompare(right.label));
};

const useColumns = (sessions: readonly AgentSession[], pick: (session: AgentSession) => ReactNode): ColumnInput<AgentSession>[] => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const { name: heading } = useListColumns();
  const words = useSessionWords();
  const nameOf = useHostName();
  const pathInWords = usePathInWords();
  return useMemo(
    () => [
      { key: "pick", header: t("storage.out.column"), accessor: pick },
      { key: "title", header: heading, sortable: true, sortValue: words.title, accessor: wordsCell(words.title, NAME_WIDTH) },
      {
        key: AGENT_COLUMN,
        header: t("storage.columns.agent"),
        sortable: true,
        sortValue: ({ agent }) => nameOf(agent),
        filter: { type: "select", external: true, options: [...new Set(sessions.map(({ agent }) => agent))].map((agent) => ({ value: agent, label: nameOf(agent) })) },
        accessor: agentCell,
      },
      {
        key: "project",
        header: t("storage.columns.project"),
        sortable: true,
        sortValue: words.project,
        filter: { type: "select", external: true, options: projectOptions(sessions, pathInWords), getValue: ({ project }) => project?.path ?? "" },
        accessor: projectCell,
      },
      { key: SIZE_COLUMN, header: t("storage.columns.size"), align: "end", sortable: true, sortValue: ({ bytes }) => bytes, accessor: lineCell(words.size, ({ bytes }) => bytes === null) },
      { key: USED_COLUMN, header: t("storage.columns.used"), sortable: true, sortValue: ({ usedAt }) => usedAt, accessor: momentCell(words.used) },
      {
        key: "running",
        header: t("storage.columns.running"),
        sortable: true,
        sortValue: runningOf,
        filter: { type: "select", external: true, options: Object.values(RUNNING).map((running) => ({ value: running, label: t(`storage.running.${running}`) })), getValue: runningOf },
        accessor: runningCell,
      },
      {
        key: "folder",
        header: t("storage.columns.folder"),
        hidden: true,
        filter: { type: "select", external: true, options: Object.values(FOLDERS).map((folder) => ({ value: folder, label: t(`storage.folder.${folder}`) })), getValue: folderOf },
        accessor: (session) => t(`storage.folder.${folderOf(session)}`),
      },
      {
        key: "pointers",
        header: t("storage.columns.pointers"),
        filter: { type: "select", external: true, options: Object.values(POINTED).map((kind) => ({ value: kind, label: t(`storage.pointers.${kind}`) })), getValue: pointedOf },
        accessor: pointersCell,
      },
    ],
    [t, heading, words, nameOf, pathInWords, sessions, pick],
  );
};

const NO_SESSIONS: readonly AgentSession[] = [];
const NO_AGENTS: readonly SessionAgent[] = [];

/** Every session of every agent, the largest first: searched, filtered and sorted, each opening in full, and chosen ones moved to the Trash. */
export const SessionsList = () => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const read = useAgentSessions();
  const alert = useSessionAlert();
  const told = useAlertSessions(alert.kind);
  /** The sessions the alert the person came from is about; all of them without one. */
  const named = useMemo(() => (alert.kind === null ? undefined : told.data?.sessions.map(sessionKey)), [alert.kind, told.data]);
  const all = read.data?.sessions ?? NO_SESSIONS;
  const sessions = useMemo(() => {
    const keys = new Set(named);
    return named === undefined ? all : all.filter((session) => keys.has(sessionKey(session)));
  }, [all, named]);
  const { pick, choosing, result, bar } = useTakingOut(sessions, read.data?.agents ?? NO_AGENTS, named);
  // The whole list does not flash by before the part of it the person asked for.
  const isWaiting = read.isPending || (alert.kind !== null && told.isPending);
  const columns = useColumns(sessions, pick);
  const card = useCallback((session: AgentSession) => <SessionCard session={session} pick={pick(session)} />, [pick]);
  const [open, setOpen] = useState<AgentSession | null>(null);
  const start = useMemo<StartOrder>(() => ({ column: SIZE_COLUMN, direction: SORT_DESCENDING, columns: columns.flatMap((column) => ("key" in column && "sortable" in column ? [column.key] : [])), note: t("storage.largestFirst") }), [columns, t]);
  return (
    <>
      {alert.kind !== null && <OfAlert kind={alert.kind} how="only" onAll={alert.clear} />}
      {result}
      <QueryState isPending={isWaiting} error={read.error ?? told.error} hasData={!isWaiting && read.data !== undefined} onRetry={() => { void read.refetch(); if (alert.kind !== null) void told.refetch(); }}>
        {sessions.length === 0 ? (
          <StateView state={{ kind: "empty", message: t(named === undefined ? "storage.nothing" : "alerts.gone") }} />
        ) : (
          <CatalogTable<AgentSession>
            tableId="agent-sessions"
            label={t("storage.title")}
            title={t("storage.title")}
            rows={sessions}
            rowKey={sessionKey}
            onRowClick={setOpen}
            columns={columns}
            card={card}
            choosing={choosing}
            highestFirst={HIGHEST_FIRST}
            startOrder={start}
            paged
          />
        )}
      </QueryState>
      {bar}
      <SessionDialog session={open} onClose={() => { setOpen(null); }} />
    </>
  );
};
