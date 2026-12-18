import { CardTitle } from "@shared/table/CardTitle";
import type { ChatSessionSummary } from "@contracts/chat";
import { SESSION_STATES } from "@contracts/chat";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Badge, Box, Group, Stack, Text } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { CatalogTable } from "@shared/table/CatalogTable";
import { PageHeading, PagePrimary } from "@shared/ui/PageActions";
import { IconMessagePlus } from "@tabler/icons-react";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import type { ColumnInput } from "@adapttable/mantine";
import type { TFunction } from "i18next";
import { useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useLocation, useNavigate, useParams } from "react-router";
import { useSessions } from "@shared/chat/api";
import { useAgents, useAgentTitle, useModelName } from "@shared/agents/use-agents";
import { handBackToPanel, useChatPanel } from "@shared/chat/panel";
import { openSessionWindow } from "./chat-panel";
import classes from "./chat.module.css";
import type { ChatPlace } from "./chat-place";
import { ChatView } from "./ChatView";
import { sessionPath, sessionWindowPath } from "./paths";
import { SESSION_STATE_COLORS } from "./session-state";
import { enumOf } from "@shared/catalog/arguments";
import { PROJECTS_LIST_PATH } from "@shared/project-tabs";

/** The key the router gives the page the app was opened on. */
const FIRST_LOCATION = "default";

/** How the agent column names an agent and a model: as the pickers do. */
interface SeatNames {
  /** Every agent the list names. */
  readonly hosts: readonly string[];
  readonly agent: (host: string) => string;
  readonly model: (id: string) => string;
}

/** Who a conversation is with: its agent, its model and its effort. */
const seatText = (session: ChatSessionSummary, names: SeatNames): string =>
  [session.connection === null ? names.agent(session.host) : `${names.agent(session.host)}/${session.connection}`, session.model === null ? null : names.model(session.model), session.effort]
    .filter((part) => part !== null)
    .join(" · ");

/** One conversation's card: what it is about, who it is with, where it stands and when it began. */
const SessionCard = ({ session, names }: Readonly<{ session: ChatSessionSummary; names: SeatNames }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const format = useFormat();
  return (
    <Stack gap="xs" data-testid="session-card">
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <CardTitle fw={600} lineClamp={2}>
          {session.title}
        </CardTitle>
        <Badge color={SESSION_STATE_COLORS[session.state]}>{t(`state.${session.state}`)}</Badge>
      </Group>
      <Text size="xs" c="dimmed">
        {seatText(session, names)}
      </Text>
      <Text size="xs" c="dimmed">
        {format.dateTime(session.createdAt)}
      </Text>
    </Stack>
  );
};

/** The sessions table's columns. */
const sessionsColumnsOf = (t: TFunction<typeof NAMESPACES.chat>, format: ReturnType<typeof useFormat>, names: SeatNames): ColumnInput<ChatSessionSummary>[] => [
  { key: "title", header: t("columns.title"), sortable: true },
  {
    key: "host",
    header: t("columns.host"),
    sortable: true,
    filter: { type: "select", external: true, options: names.hosts.map((host) => ({ value: host, label: names.agent(host) })) },
    accessor: (session) => seatText(session, names),
  },
  {
    key: "state",
    header: t("columns.state"),
    sortable: true,
    filter: { type: "select", external: true, options: Object.values(SESSION_STATES).map((state) => ({ value: state, label: t(`state.${state}`) })) },
    accessor: (session) => (
      <Badge variant="light" color={SESSION_STATE_COLORS[session.state]}>
        {t(`state.${session.state}`)}
      </Badge>
    ),
  },
  { key: "createdAt", header: t("columns.started"), sortable: true, accessor: (session) => format.dateTime(session.createdAt) },
];

/** Every conversation kept in the person's app folder, newest first; one opens in the panel, beside the list. */
export const SessionsPage = () => {
  const { t } = useTranslation(NAMESPACES.chat);
  const format = useFormat();
  const agent = useAgentTitle();
  const model = useModelName();
  const { agents } = useAgents();
  const sessions = useSessions();
  const hosts = [...new Set((sessions.data?.sessions ?? []).map((session) => session.host))].sort((left, right) => left.localeCompare(right));
  // The names change only when an agent or its models answer, so the columns are rebuilt then.
  const named = agents.map((each) => `${each.host}:${String(each.models.length)}`).join(",");
  const names = useMemo<SeatNames>(() => ({ hosts, agent, model }), [named, hosts.join(",")]);
  const sessionsColumns = useMemo(() => sessionsColumnsOf(t, format, names), [t, format, names]);
  const sessionCard = useCallback((session: ChatSessionSummary) => <SessionCard session={session} names={names} />, [names]);
  const panel = useChatPanel();
  const list = sessions.data?.sessions ?? [];
  const ids = list.map((session) => session.id);

  useAction(
    () => ({
      descriptor: {
        key: "session.open",
        kind: ACTION_KINDS.navigate,
        description: "Open a conversation in the assistant's panel, beside the page.",
        arguments: {
          type: "object",
          properties: { sessionId: { type: "string", enum: enumOf(ids), description: "The conversation." } },
          required: ["sessionId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: (args) => { panel.open({ sessionId: String(args.sessionId) }); },
    }),
    [ids.join("|"), panel.open],
  );

  return (
    <Stack gap="md">
      <PageHeading name={t("sessions")} />
      <PagePrimary label={t("newAssistant")} icon={<IconMessagePlus size={16} />} onClick={() => { panel.open({ sessionId: null }); }} />
      <QueryState isPending={sessions.isPending} error={sessions.error} hasData={sessions.data !== undefined} onRetry={() => void sessions.refetch()}>
        {list.length === 0 ? (
          <StateView state={{ kind: "empty", message: t("noSessions"), action: { label: t("newAssistant"), onClick: () => { panel.open({ sessionId: null }); } } }} />
        ) : (
          <CatalogTable<ChatSessionSummary>
            tableId="sessions"
            label={t("sessions")}
            rows={list}
            rowKey={(session) => session.id}
            paged
            onRowClick={(session) => { panel.open({ sessionId: session.id }); }}
            columns={sessionsColumns}
            card={sessionCard}
          />
        )}
      </QueryState>
    </Stack>
  );
};

/** One conversation as a full page. */
export const SessionPage = () => {
  const { sessionId = "" } = useParams();
  const panel = useChatPanel();
  const navigate = useNavigate();
  // A page opened from its address has nothing of the app behind it to go back to.
  const isFirst = useLocation().key === FIRST_LOCATION;
  const move = (place: ChatPlace, id: string) => {
    if (place === "window") openSessionWindow(id);
    if (place === "panel") {
      panel.open({ sessionId: id });
      if (isFirst) void navigate(PROJECTS_LIST_PATH);
      else void navigate(-1);
    }
  };
  return (
    <Box className={classes.page} data-fill-page>
      <ChatView key={sessionId} sessionId={sessionId} place="page" onMove={move} onStarted={(id) => void navigate(sessionPath(id))} />
    </Box>
  );
};

/** One conversation in a window of its own. Its agent still drives the main window. */
export const SessionWindow = () => {
  const { sessionId = "" } = useParams();
  const navigate = useNavigate();
  const move = (place: ChatPlace, id: string) => {
    if (place !== "panel") return;
    handBackToPanel(id);
    window.close();
  };
  return (
    <Box h="100vh" p="sm">
      <ChatView key={sessionId} sessionId={sessionId} place="window" onMove={move} onStarted={(id) => void navigate(sessionWindowPath(id))} />
    </Box>
  );
};
