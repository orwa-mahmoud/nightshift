import type { AgentSession } from "@contracts/agent-sessions";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { HostMark } from "@shared/agents/HostMark";
import { useHostName } from "@shared/agents/use-host-name";
import { objectSchema, requiredTextArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { agentSessionPath } from "@shared/control-room-paths";
import { Figure, Figures } from "@shared/computer-use/Figure";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { WrappedPath } from "@shared/ui/listed";
import { StateView } from "@shared/ui/StateView";
import { IconBook2, IconFolderOpen } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { showSession } from "./api";
import { FolderMark, PointerLinks, RunningMark } from "./SessionMarks";
import { useSessionWords } from "./words";

const SHOW_KEY = "control-room.show-session";

const SessionView = ({ session }: Readonly<{ session: AgentSession }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const words = useSessionWords();
  const nameOf = useHostName();
  const { call, busy, error, done } = useClick();
  useAction(
    () => ({
      descriptor: {
        key: SHOW_KEY,
        kind: ACTION_KINDS.navigate,
        description: "Show one session of an agent in the system's file manager. Nothing is changed.",
        arguments: objectSchema({ agent: { type: "string", enum: [session.agent], description: "The agent's key." }, id: { type: "string", enum: [session.id], description: "The session's id." } }, ["agent", "id"]),
      },
      run: (args) => showSession({ agent: requiredTextArgument(args, "agent"), id: requiredTextArgument(args, "id") }),
    }),
    [session.agent, session.id],
  );
  return (
    <Stack gap="md" data-testid="session-details">
      <Group gap="xs">
        <HostMark host={session.agent} />
        <Text size="sm" fw={500}>{nameOf(session.agent)}</Text>
        <RunningMark session={session} />
        <FolderMark session={session} />
      </Group>
      <Figures>
        <Figure label={t("storage.columns.size")} words={words.size(session)} unread={session.bytes === null} leads note={session.bytes === null ? t("storage.sharedMeans") : null} />
        <Figure label={t("storage.columns.used")} words={words.used(session)} unread={session.usedAt === null} />
      </Figures>
      <Stack gap={4}>
        <Text size="xs" c="dimmed">{t("storage.columns.project")}</Text>
        <Text size="sm"><bdi>{words.project(session)}</bdi></Text>
        {session.folder !== null && <WrappedPath path={session.folder} />}
      </Stack>
      <Stack gap={4}>
        <Text size="xs" c="dimmed">{t("storage.columns.pointers")}</Text>
        {session.pointers.length === 0 ? <Text size="sm">{t("storage.pointers.none")}</Text> : <PointerLinks pointers={session.pointers} />}
      </Stack>
      {session.stays !== null && <Text size="sm" c="dimmed" data-testid="session-stays">{t("storage.out.cannot", { why: t(`storage.stays.${session.stays}`) })}</Text>}
      <DialogFooter note={error === null ? done && <Text size="sm" role="status">{t("storage.shown")}</Text> : <StateView state={{ kind: "failed", message: error }} />}>
        <Button variant="light" leftSection={<IconFolderOpen size={16} />} loading={busy !== null} onClick={() => { call(SHOW_KEY, { agent: session.agent, id: session.id }); }}>
          {t("storage.show")}
        </Button>
        <Button component={Link} to={agentSessionPath(session.agent, session.id)} leftSection={<IconBook2 size={16} />}>
          {t("read.open")}
        </Button>
      </DialogFooter>
    </Stack>
  );
};

/** One session in full: what it takes, where it worked, what points to it, and the way to its folder. */
export const SessionDialog = ({ session, onClose }: Readonly<{ session: AgentSession | null; onClose: () => void }>) => {
  const words = useSessionWords();
  return (
    <Dialog opened={session !== null} onClose={onClose} title={session === null ? "" : <bdi>{words.title(session)}</bdi>}>
      {session !== null && <SessionView session={session} />}
    </Dialog>
  );
};
