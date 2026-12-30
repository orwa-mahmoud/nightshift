import { type ListColumns, useListColumns } from "@shared/table/list-columns";
import { useShown } from "@shared/hooks/use-shown";
import { freshPage } from "@shared/ui/fresh-page";
import { CardTitle } from "@shared/table/CardTitle";
import type { ChatSessionSummary } from "@contracts/chat";
import { SESSION_STATES } from "@contracts/chat";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { toggled } from "@core/lists";
import { REMOVES } from "@core/theme";
import { ActionIcon, Badge, Box, Button, Checkbox, Group, Menu, Stack, Text, TextInput } from "@mantine/core";
import { useWaitingSessions, WAITS_COLOR } from "@shared/approval/asks";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { type ClickState, useClicksOn } from "@shared/catalog/use-clicks-on";
import { useFormat } from "@shared/format";
import { CatalogTable } from "@shared/table/CatalogTable";
import { PageHeading, PagePrimary } from "@shared/ui/PageActions";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { IconDots, IconMessagePlus, IconPencil, IconTrash, IconMessages } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import type { ColumnInput } from "@adapttable/mantine";
import type { TFunction } from "i18next";
import { useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useLocation, useNavigate, useParams } from "react-router";
import { deleteSession, renameSession, useSessions } from "@shared/chat/api";
import { useAgents, useAgentTitle, useModelName } from "@shared/agents/use-agents";
import { useConnectionLabel } from "@shared/agents/use-seat-name";
import { handBackToPanel, useChatPanel } from "@shared/chat/panel";
import { openSessionWindow } from "./chat-window";
import classes from "./chat.module.css";
import type { ChatPlace } from "./chat-place";
import { ChatView } from "./ChatView";
import { sessionPath, sessionWindowPath } from "./paths";
import { isAnswering, SESSION_STATE_COLORS } from "./session-state";
import { enumOf, requiredTextArgument, textListArgument } from "@shared/catalog/arguments";
import { PROJECTS_LIST_PATH } from "@shared/project-tabs";

const RENAME_KEY = "session.rename";
const DELETE_KEY = "session.delete";
/** The longest name a conversation takes. */
const NAME_CHARS = 200;
/** The key the router gives the page the app was opened on. */
const FIRST_LOCATION = "default";

/** How the agent column names an agent, its connection and a model: as the pickers do. */
interface SeatNames {
  /** Every agent the list names. */
  readonly hosts: readonly string[];
  readonly agent: (host: string) => string;
  readonly connection: (host: string, connection: string) => string;
  readonly model: (id: string) => string;
}

/** Who a conversation is with: its agent, its connection when it is not the agent's default, its model and its effort. */
const seatText = ({ host, connection, model, effort }: ChatSessionSummary, names: SeatNames): string =>
  [names.agent(host), connection === null ? null : names.connection(host, connection), model === null ? null : names.model(model), effort].filter((part) => part !== null).join(" · ");

/** What can be done with a conversation where it is listed. */
interface SessionTools {
  readonly chosen: readonly string[];
  readonly choose: (id: string, on: boolean) => void;
  readonly rename: (session: ChatSessionSummary) => void;
  readonly remove: (session: ChatSessionSummary) => void;
  /** How deleting a conversation stands. */
  readonly deleting: (id: string) => ClickState;
}

/** Choosing a conversation for what is done with several; one still answering is stopped first. */
const Pick = ({ session, tools }: Readonly<{ session: ChatSessionSummary; tools: SessionTools }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  return (
    <Checkbox size="sm" aria-label={t("manage.pick", { title: session.title })} disabled={isAnswering(session)} checked={tools.chosen.includes(session.id)} onClick={(event) => { event.stopPropagation(); }} onChange={(event) => { tools.choose(session.id, event.currentTarget.checked); }} />
  );
};

const More = ({ session, tools }: Readonly<{ session: ChatSessionSummary; tools: SessionTools }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  return (
    <Box onClick={(event) => { event.stopPropagation(); }}>
      <Menu position="bottom-end" withinPortal>
        <Menu.Target>
          <ActionIcon variant="subtle" color="gray" aria-label={t("manage.more", { title: session.title })} loading={tools.deleting(session.id).busy !== null}>
            <IconDots size={16} />
          </ActionIcon>
        </Menu.Target>
        <Menu.Dropdown>
          <Menu.Item leftSection={<IconPencil size={16} />} onClick={() => { tools.rename(session); }}>
            {t("manage.rename")}
          </Menu.Item>
          <Menu.Item leftSection={<IconTrash size={16} />} color={REMOVES} disabled={isAnswering(session)} onClick={() => { tools.remove(session); }}>
            {isAnswering(session) ? t("manage.stopFirst") : t("manage.delete")}
          </Menu.Item>
        </Menu.Dropdown>
      </Menu>
    </Box>
  );
};

/** Why deleting this conversation did not work. */
const NotDeleted = ({ session, tools }: Readonly<{ session: ChatSessionSummary; tools: SessionTools }>) => {
  const { error } = tools.deleting(session.id);
  return error === null ? null : <Text size="xs" c="red" role="alert">{error}</Text>;
};

/** Where a conversation stands: that its agent waits for the person comes before what it is doing. */
const Stands = ({ session }: Readonly<{ session: ChatSessionSummary }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { t: tApproval } = useTranslation(NAMESPACES.approval);
  const waits = useWaitingSessions().includes(session.id);
  return (
    <Badge variant={waits ? "filled" : "light"} color={waits ? WAITS_COLOR : SESSION_STATE_COLORS[session.state]} style={{ alignSelf: "flex-start" }} data-waits={waits}>
      {waits ? tApproval("notice.mark") : t(`state.${session.state}`)}
    </Badge>
  );
};

/** One conversation's card: what it is about, who it is with, where it stands and when it began. */
const SessionCard = ({ session, names, tools }: Readonly<{ session: ChatSessionSummary; names: SeatNames; tools: SessionTools }>) => {
  const format = useFormat();
  return (
    <Stack gap="xs" data-testid="session-card">
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <CardTitle fw={600} lineClamp={2} style={{ flex: 1, minWidth: 0 }}>
          <bdi>{session.title}</bdi>
        </CardTitle>
        <Pick session={session} tools={tools} />
      </Group>
      <Stands session={session} />
      <Text size="xs" c="dimmed">
        {seatText(session, names)}
      </Text>
      <Group justify="space-between" wrap="nowrap">
        <Text size="xs" c="dimmed">
          {format.dateTime(session.createdAt)}
        </Text>
        <More session={session} tools={tools} />
      </Group>
      <NotDeleted session={session} tools={tools} />
    </Stack>
  );
};

/** The sessions table's columns. */
const sessionsColumnsOf = (t: TFunction<typeof NAMESPACES.chat>, shared: ListColumns, names: SeatNames, tools: SessionTools): ColumnInput<ChatSessionSummary>[] => [
  { key: "pick", header: t("manage.choose"), accessor: (session) => <Pick session={session} tools={tools} /> },
  { key: "title", header: shared.name, sortable: true },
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
    accessor: (session) => <Stands session={session} />,
  },
  shared.created({ at: (session) => session.createdAt }),
  shared.updated({ at: (session) => session.updatedAt }),
  { key: "actions", header: t("manage.actions"), accessor: (session) => <More session={session} tools={tools} /> },
];

/** The conversation's new name. */
const RenameDialog = ({ session, onClose }: Readonly<{ session: ChatSessionSummary; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { t: tCommon } = useTranslation();
  const [title, setTitle] = useState(session.title);
  const { call, busy, error } = useClick();
  return (
    <Dialog opened onClose={onClose} title={t("manage.renameTitle")}>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          call(RENAME_KEY, { sessionId: session.id, title: title.trim() }, onClose);
        }}
      >
        <Stack gap="md">
          <TextInput label={t("manage.name")} value={title} onChange={(event) => { setTitle(event.currentTarget.value); }} maxLength={NAME_CHARS} error={title.trim() === "" ? t("manage.nameNeeded") : undefined} dir="auto" required data-autofocus />
          <DialogFooter note={error !== null && <StateView state={{ kind: "failed", message: error }} />}>
            <Button variant="default" onClick={onClose}>{tCommon("actions.cancel")}</Button>
            <Button type="submit" loading={busy !== null} disabled={title.trim() === ""}>{tCommon("actions.save")}</Button>
          </DialogFooter>
        </Stack>
      </form>
    </Dialog>
  );
};

/** Every conversation kept in the person's app folder, newest first; one opens in the panel, beside the list. */
export const SessionsPage = () => {
  const { t } = useTranslation(NAMESPACES.chat);
  const agent = useAgentTitle();
  const connection = useConnectionLabel();
  const model = useModelName();
  const { agents } = useAgents();
  const sessions = useSessions();
  const hosts = [...new Set((sessions.data?.sessions ?? []).map((session) => session.host))].sort((left, right) => left.localeCompare(right));
  // The names change only when an agent or its models answer, so the columns are rebuilt then.
  const named = agents.map((each) => `${each.host}:${String(each.models.length)}`).join(",");
  const names = useMemo<SeatNames>(() => ({ hosts, agent, connection, model }), [named, hosts.join(",")]);
  const [chosen, setChosen] = useState<readonly string[]>([]);
  const [renaming, setRenaming] = useState<ChatSessionSummary | null>(null);
  const [removing, setRemoving] = useState<readonly ChatSessionSummary[]>([]);
  const { click, of } = useClicksOn("conversations");
  const tools = useMemo<SessionTools>(() => ({
    chosen,
    choose: (id, on) => { setChosen((now) => toggled(now, id, on)); },
    rename: setRenaming,
    remove: (session) => { setRemoving([session]); },
    deleting: of,
  }), [chosen, of]);
  const shared = useListColumns();
  const sessionsColumns = useMemo(() => sessionsColumnsOf(t, shared, names, tools), [t, shared, names, tools]);
  const sessionCard = useCallback((session: ChatSessionSummary) => <SessionCard session={session} names={names} tools={tools} />, [names, tools]);
  const queryClient = useQueryClient();
  const panel = useChatPanel();
  const list = sessions.data?.sessions ?? [];
  const ids = list.map((session) => session.id);
  const picked = list.filter((session) => chosen.includes(session.id) && !isAnswering(session));
  const refresh = () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });

  useAction(
    () => ({
      descriptor: {
        key: RENAME_KEY,
        kind: ACTION_KINDS.write,
        description: "Rename a conversation kept in the app.",
        arguments: {
          type: "object",
          properties: { sessionId: { type: "string", enum: enumOf(ids), description: "The conversation." }, title: { type: "string", description: "Its new name." } },
          required: ["sessionId", "title"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: async (args) => {
        const renamed = await renameSession(requiredTextArgument(args, "sessionId"), requiredTextArgument(args, "title"));
        await refresh();
        return { sessionId: renamed.id, title: renamed.title };
      },
    }),
    [ids.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: DELETE_KEY,
        kind: ACTION_KINDS.destructive,
        description: "Delete the app's copy of conversations, one or several, with the files sent in them. What the agent's own program kept stays, and so does every record of a shift. One still answering is refused: stop it first. A planning council's conversation goes with its council.",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { sessionIds: { type: "array", items: { type: "string", enum: enumOf(ids) }, minItems: 1, uniqueItems: true, description: "The conversations." } },
          required: ["sessionIds"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: async (args) => {
        const wanted = textListArgument(args.sessionIds, "sessionIds");
        // What was deleted before a refusal stays deleted.
        try {
          for (const id of wanted) {
            await deleteSession(id);
            panel.drop(id);
          }
        } finally {
          setChosen((now) => now.filter((id) => !wanted.includes(id)));
          await refresh();
        }
        return { deleted: wanted.length };
      },
    }),
    [ids.join("|"), panel.drop],
  );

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
      run: (args) => { panel.open({ sessionId: requiredTextArgument(args, "sessionId") }); },
    }),
    [ids.join("|"), panel.open],
  );

  return (
    <Stack gap="md">
      <PageHeading name={t("sessions")} />
      <PagePrimary label={t("newAssistant")} icon={<IconMessagePlus size={16} />} onClick={() => { panel.open({ sessionId: null }); }} />
      {picked.length > 0 && (
        <Group gap="xs" justify="flex-end" data-testid="picked">
          <Text size="sm">{t("manage.count", { number: picked.length })}</Text>
          <Button size="compact-sm" variant="subtle" onClick={() => { setChosen([]); }}>{t("manage.clear")}</Button>
          <Button size="compact-sm" variant="light" color="red" leftSection={<IconTrash size={14} />} onClick={() => { setRemoving(picked); }}>{t("manage.delete")}</Button>
        </Group>
      )}
      <QueryState isPending={sessions.isPending} error={sessions.error} hasData={sessions.data !== undefined} onRetry={() => void sessions.refetch()}>
        {list.length === 0 ? (
          <StateView state={{ kind: "empty", icon: IconMessages, title: t("noSessionsTitle"), message: t("noSessions"), action: { label: t("newAssistant"), onClick: () => { panel.open({ sessionId: null }); } } }} />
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
      {renaming !== null && <RenameDialog session={renaming} onClose={() => { setRenaming(null); }} />}
      <ConfirmDialog
        opened={removing.length > 0}
        title={removing.length === 1 ? t("manage.deleteTitle", { title: removing[0]?.title ?? "" }) : t("manage.deleteTitleMany", { number: removing.length })}
        body={t("manage.deleteBody")}
        action={t("manage.delete")}
        onClose={() => { setRemoving([]); }}
        onConfirm={() => { for (const { id } of removing) void click(id, DELETE_KEY, { sessionIds: [id] }); }}
      />
    </Stack>
  );
};

const PageOfOne = () => {
  const { sessionId = "" } = useParams();
  const panel = useChatPanel();
  const navigate = useNavigate();
  const isShown = useShown();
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
      <ChatView sessionId={sessionId} place="page" onMove={move} onStarted={(id) => { if (isShown()) void navigate(sessionPath(id)); }} />
    </Box>
  );
};

/** One conversation as a full page. */
export const SessionPage = freshPage(PageOfOne);

const WindowOfOne = () => {
  const { sessionId = "" } = useParams();
  const navigate = useNavigate();
  const isShown = useShown();
  const move = (place: ChatPlace, id: string) => {
    if (place !== "panel") return;
    handBackToPanel(id);
    window.close();
  };
  return (
    <Box h="100dvh" p="sm">
      <ChatView sessionId={sessionId} place="window" onMove={move} onStarted={(id) => { if (isShown()) void navigate(sessionWindowPath(id)); }} />
    </Box>
  );
};

/** One conversation in a window of its own. Its agent still drives the main window. */
export const SessionWindow = freshPage(WindowOfOne);
