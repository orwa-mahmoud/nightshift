import type { ChatSessionSummary } from "@contracts/chat";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Badge, Box, Stack } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { CatalogTable } from "@shared/table/CatalogTable";
import { PageAction, PageHeading } from "@shared/ui/PageActions";
import { IconMessagePlus } from "@tabler/icons-react";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import type { ColumnInput } from "@adapttable/mantine";
import type { TFunction } from "i18next";
import { useMemo } from "react";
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
  readonly agent: (host: string) => string;
  readonly model: (id: string) => string;
}

/** The sessions table's columns. */
const sessionsColumnsOf = (t: TFunction<typeof NAMESPACES.chat>, format: ReturnType<typeof useFormat>, names: SeatNames): ColumnInput<ChatSessionSummary>[] => [
  { key: "title", header: t("columns.title"), sortable: true },
  {
    key: "host",
    header: t("columns.host"),
    sortable: true,
    accessor: (session) =>
      [session.connection === null ? names.agent(session.host) : `${names.agent(session.host)}/${session.connection}`, session.model === null ? null : names.model(session.model), session.effort]
        .filter((part) => part !== null)
        .join(" · "),
  },
  {
    key: "state",
    header: t("columns.state"),
    accessor: (session) => (
      <Badge variant="light" color={SESSION_STATE_COLORS[session.state]}>
        {t(`state.${session.state}`)}
      </Badge>
    ),
  },
  { key: "createdAt", header: t("columns.started"), sortable: true, accessor: (session) => format.dateTime(session.createdAt) },
];

/** Every conversation kept in the person's app folder, newest first. */
export const SessionsPage = () => {
  const { t } = useTranslation(NAMESPACES.chat);
  const format = useFormat();
  const agent = useAgentTitle();
  const model = useModelName();
  const { agents } = useAgents();
  // The names change only when an agent or its models answer, so the columns are rebuilt then.
  const named = agents.map((each) => `${each.host}:${String(each.models.length)}`).join(",");
  const sessionsColumns = useMemo(() => sessionsColumnsOf(t, format, { agent, model }), [t, format, named]);
  const sessions = useSessions();
  const navigate = useNavigate();
  const panel = useChatPanel();
  const list = sessions.data?.sessions ?? [];
  const ids = list.map((session) => session.id);

  useAction(
    () => ({
      descriptor: {
        key: "session.open",
        kind: ACTION_KINDS.navigate,
        description: "Open a conversation as a page.",
        arguments: {
          type: "object",
          properties: { sessionId: { type: "string", enum: enumOf(ids), description: "The conversation." } },
          required: ["sessionId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: async (args) => navigate(sessionPath(String(args.sessionId))),
    }),
    [ids.join("|"), navigate],
  );

  return (
    <Stack gap="md">
      <PageHeading name={t("sessions")} />
      <PageAction label={t("newAssistant")} icon={<IconMessagePlus size={16} />} onClick={() => { panel.open({ sessionId: null }); }} />
      <QueryState isPending={sessions.isPending} error={sessions.error} hasData={sessions.data !== undefined} onRetry={() => void sessions.refetch()}>
        {list.length === 0 ? (
          <StateView state={{ kind: "empty", message: t("noSessions"), action: { label: t("newAssistant"), onClick: () => { panel.open({ sessionId: null }); } } }} />
        ) : (
          <CatalogTable<ChatSessionSummary>
            tableId="sessions"
            label={t("sessions")}
            rows={list}
            rowKey={(session) => session.id}
            onRowClick={(session) => void navigate(sessionPath(session.id))}
            columns={sessionsColumns}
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
