import { SESSION_STANDINGS, type SessionStanding, type ShowSessionRequest } from "@contracts/agent-sessions";
import { ACTION_KINDS } from "@contracts/catalog";
import type { KeptEvent } from "@contracts/chat";
import { DEFAULT_SHOW_TOOL_CALLS } from "@contracts/settings";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Anchor, Box, Button, Group, ScrollArea, Stack, Text } from "@mantine/core";
import { HostMark } from "@shared/agents/HostMark";
import { useHostName } from "@shared/agents/use-host-name";
import { isNotThere } from "@shared/api/client";
import { useFailureText } from "@shared/api/failure";
import { isRecord, objectSchema, requiredTextArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { CONTROL_ROOM_PAGE_PATHS } from "@shared/control-room-paths";
import { projectShiftPath } from "@shared/project-tabs";
import { useSettings } from "@shared/settings/use-settings";
import { freshPage } from "@shared/ui/fresh-page";
import { WrappedPath } from "@shared/ui/listed";
import { PageHeading } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { IconArrowDown, IconMessages } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useLayoutEffect, useMemo, useRef } from "react";
import { useTranslation } from "react-i18next";
import { Link, Navigate, useNavigate, useParams } from "react-router";
import classes from "./chat.module.css";
import { sessionPath } from "./paths";
import { Thread } from "./Thread";
import { useAppLinks } from "./use-app-links";
import { useFollowEnd } from "./use-follow-end";
import { openAsChat, type Said, useSaid } from "./use-said";
import { useThread } from "./use-thread";

const OPEN_KEY = "control-room.open-session";

const NO_EVENTS: readonly KeptEvent[] = [];

/** What was said, closed by the end of its turn once no program works it: a call it left without an answer does not run. */
const eventsOf = (said: Said | undefined): readonly KeptEvent[] => {
  const events = said?.events ?? NO_EVENTS;
  const last = events.at(-1);
  if (last === undefined || said?.standing.kind !== SESSION_STANDINGS.ended) return events;
  return [...events, { seq: last.seq + 1, turn: 0, at: last.at, event: { kind: "turn-end", isError: false, text: "" } }];
};

/** Opens an ended session as a chat of the app that goes on with it, and leads there. */
const GoOn = ({ session: { agent, id } }: Readonly<{ session: ShowSessionRequest }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const { call, busy, error, result } = useClick();
  useAction(
    () => ({
      descriptor: {
        key: OPEN_KEY,
        kind: ACTION_KINDS.navigate,
        description: "Open this ended session of an agent as a chat of the app that goes on with it. The agent works only once a message is sent.",
        arguments: objectSchema({ agent: { type: "string", enum: [agent], description: "The agent's key." }, id: { type: "string", enum: [id], description: "The session's id." } }, ["agent", "id"]),
      },
      run: async (args) => {
        const opened = await openAsChat({ agent: requiredTextArgument(args, "agent"), id: requiredTextArgument(args, "id") });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
        return opened;
      },
    }),
    [agent, id, queryClient],
  );
  const opened = isRecord(result) && typeof result.sessionId === "string" ? result.sessionId : null;
  useEffect(() => {
    if (opened !== null) void navigate(sessionPath(opened));
  }, [opened, navigate]);
  return (
    <>
      <Group justify="space-between" gap="xs">
        <Text size="sm" c="dimmed">{t("read.ended")}</Text>
        <Button size="compact-md" leftSection={<IconMessages size={16} />} loading={busy !== null} onClick={() => { call(OPEN_KEY, { agent, id }); }}>
          {t("read.goOn")}
        </Button>
      </Group>
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </>
  );
};

/** Where the person can write to the session, in the place where a chat has its message box. */
const WhereToWrite = ({ session, standing }: Readonly<{ session: ShowSessionRequest; standing: SessionStanding }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const nameOf = useHostName();
  if (standing.kind === SESSION_STANDINGS.ended) {
    if (standing.opens && !standing.folderGone) return <GoOn session={session} />;
    return <Text size="sm" c="dimmed">{standing.folderGone ? t("read.folderGone") : t("read.opensNot", { agent: nameOf(session.agent) })}</Text>;
  }
  if (standing.kind === SESSION_STANDINGS.shift) {
    const { projectId, shiftId, title } = standing.shift;
    return (
      <Text size="sm" c="dimmed">
        {t("read.shift")}{" "}
        <Anchor component={Link} to={projectShiftPath(projectId, shiftId)} inherit dir="auto">{title}</Anchor>
      </Text>
    );
  }
  if (standing.kind === SESSION_STANDINGS.elsewhere) {
    const { program, isApplication } = standing;
    const inProgram = isApplication ? "read.application" : "read.terminal";
    return <Text size="sm" c="dimmed">{program === null ? t("read.elsewhere") : t(inProgram, { program })}</Text>;
  }
  return <Text size="sm" c="dimmed">{t("read.unknown")}</Text>;
};

const ReadSession = ({ session }: Readonly<{ session: ShowSessionRequest }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const { t: tChat } = useTranslation(NAMESPACES.chat);
  const nameOf = useHostName();
  const failure = useFailureText();
  const { said, earlier } = useSaid(session);
  const { data } = said;
  const thread = useThread(useMemo(() => eventsOf(data), [data]), "", "");
  const showTools = useSettings().data?.settings.showToolCalls ?? DEFAULT_SHOW_TOOL_CALLS;
  const links = useAppLinks("page", null);
  const follow = useFollowEnd(`${session.agent}/${session.id}`);
  const { viewport } = follow;
  /** How far the end was from the view as the earlier part came, so that what was read stays where it is. */
  const fromEnd = useRef<number | null>(null);
  const first = data?.events?.[0]?.seq ?? null;
  useLayoutEffect(() => {
    if (fromEnd.current !== null && viewport.current !== null) viewport.current.scrollTop = viewport.current.scrollHeight - fromEnd.current;
    fromEnd.current = null;
  }, [first, viewport]);
  const showEarlier = (before: string) => {
    earlier.mutate(before, { onSuccess: () => { if (viewport.current !== null) fromEnd.current = viewport.current.scrollHeight - viewport.current.scrollTop; } });
  };
  const trail = useMemo(() => [{ label: t("title"), to: CONTROL_ROOM_PAGE_PATHS.all }, { label: t("storage.title"), to: CONTROL_ROOM_PAGE_PATHS.sessions }], [t]);
  if (data?.standing.kind === SESSION_STANDINGS.chat) return <Navigate to={sessionPath(data.standing.sessionId)} replace />;
  const before = data?.before ?? null;
  const isGone = data === undefined && isNotThere(said.error);
  return (
    <Box className={classes.named} data-fill-page>
      <Stack gap="xs" h="100%" style={{ minHeight: 0 }} data-testid="read-session">
        <PageHeading name={data?.title ?? t("storage.untitled")} trail={trail} />
        <Group gap="xs" className={classes.column}>
          <HostMark host={session.agent} />
          <Text size="sm" fw={500}>{nameOf(session.agent)}</Text>
          {data?.folder != null && <WrappedPath path={data.folder} />}
        </Group>
        <div className={classes.scroll}>
          <ScrollArea h="100%" type="auto" offsetScrollbars="present" viewportRef={viewport} viewportProps={{ style: { overflowAnchor: "none" } }} onScrollPositionChange={follow.onScroll}>
            <Stack gap="md" className={classes.column} py="xs" ref={follow.content}>
              {isGone ? (
                <StateView state={{ kind: "empty", message: t("read.gone") }} />
              ) : (
                <QueryState isPending={said.isPending} error={said.error} hasData={data !== undefined} onRetry={() => void said.refetch()}>
                  {before !== null && (
                    <Button variant="subtle" size="compact-sm" style={{ alignSelf: "center" }} loading={earlier.isPending} onClick={() => { showEarlier(before); }}>
                      {t("read.earlier")}
                    </Button>
                  )}
                  {earlier.error !== null && <StateView state={{ kind: "failed", message: failure(earlier.error) }} />}
                  {data?.events === null && <StateView state={{ kind: "empty", message: t("read.unreadable", { agent: nameOf(session.agent) }) }} />}
                  {data?.events?.length === 0 && <StateView state={{ kind: "empty", message: t("read.nothing") }} />}
                  <Thread items={thread} host={session.agent} showTools={showTools} links={links} />
                </QueryState>
              )}
            </Stack>
          </ScrollArea>
          {follow.away && (
            <Button size="compact-sm" radius="xl" variant="default" className={classes.toEnd} leftSection={<IconArrowDown size={14} aria-hidden />} onClick={follow.toEnd}>
              {tChat("thread.toEnd")}
            </Button>
          )}
        </div>
        {data !== undefined && (
          <Stack gap="xs" className={classes.column} py="xs" data-testid="where-to-write" data-standing={data.standing.kind}>
            <WhereToWrite session={session} standing={data.standing} />
          </Stack>
        )}
      </Stack>
    </Box>
  );
};

const PageOfOne = () => {
  const { agent = "", sessionId = "" } = useParams();
  return <ReadSession session={useMemo(() => ({ agent, id: sessionId }), [agent, sessionId])} />;
};

/** What was said in one session of an agent, wherever it was opened, followed while it works. */
export const ReadSessionPage = freshPage(PageOfOne);
