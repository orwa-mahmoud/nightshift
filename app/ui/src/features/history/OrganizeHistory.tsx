import { ACTION_KINDS } from "@contracts/catalog";
import { SESSION_PURPOSES } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, Paper, Stack, Text } from "@mantine/core";
import { useAgents } from "@shared/agents/use-agents";
import { ApiError } from "@shared/api/client";
import { useAction } from "@shared/catalog/context";
import { sendMessage, startSession } from "@shared/chat/api";
import { useChatPanel } from "@shared/chat/panel";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconArchive, IconSparkles } from "@tabler/icons-react";
import { useMutation } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";

/** The two ways to look after a project's filed history, each its own skill: one organizes and keeps every original, the other organizes and then deletes on the person's yes. */
export const HISTORY_SKILLS = { organize: "organize-history", cleanup: "history-cleanup" } as const;
export type HistorySkill = (typeof HISTORY_SKILLS)[keyof typeof HISTORY_SKILLS];

/** Why the session did not start: the server's reason in the person's words, or the error's own message; null when nothing failed. */
const failureOf = (error: Error | null, reason: (code: ApiError["code"]) => string): string | null => {
  if (error === null) return null;
  return error instanceof ApiError ? reason(error.code) : error.message;
};

/** Starts a conversation about the project that follows one history skill, and opens it in the panel. */
const useHistorySession = (projectId: string) => {
  const { t } = useTranslation(NAMESPACES.history);
  const { agents } = useAgents();
  const panel = useChatPanel();
  return useMutation({
    mutationFn: async (skill: HistorySkill) => {
      const host = agents.find((agent) => agent.installed && agent.plugin.installed)?.host;
      if (host === undefined) throw new Error(t("organize.needsAgent"));
      const session = await startSession({ host, purpose: SESSION_PURPOSES.review, projectId });
      await sendMessage(session.id, t(`organize.message.${skill}`));
      panel.open({ sessionId: session.id });
      return session.id;
    },
  });
};

/**
 * Organize History and History Cleanup, side by side with what each does and how they differ from
 * Archive, Cleaner and Doctor. Either starts a conversation that follows its skill; nothing runs
 * until then, and organizing never deletes.
 */
export const OrganizeHistory = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const { t: tCommon } = useTranslation();
  const start = useHistorySession(projectId);
  useAction(
    () => ({
      descriptor: {
        key: "history.organize",
        kind: ACTION_KINDS.write,
        description:
          "Start a conversation about the open project that organizes its filed history with the organize-history skill (a summary and detail files that keep every original), or with the history-cleanup skill (the same, then deleting condensed originals only on the person's yes).",
        arguments: {
          type: "object",
          properties: { skill: { type: "string", enum: Object.values(HISTORY_SKILLS), description: "organize-history keeps every original; history-cleanup deletes condensed originals on the person's yes." } },
          required: ["skill"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const skill = Object.values(HISTORY_SKILLS).find((candidate) => candidate === args.skill);
        if (skill === undefined) throw new Error(`skill is one of ${Object.values(HISTORY_SKILLS).join(", ")}`);
        return { sessionId: await start.mutateAsync(skill) };
      },
    }),
    [projectId, start.mutateAsync],
  );
  const failure = failureOf(start.error, (code) => tCommon(`errors.${code}`));
  return (
    <Paper p="md" radius="lg" className={surfaces.solid} data-testid="organize-history">
      <Stack gap="sm">
        <Text fw={600}>{t("organize.title")}</Text>
        <Text size="sm" c="dimmed">
          {t("organize.differences")}
        </Text>
        <Group gap="xs">
          <Button leftSection={<IconSparkles size={16} />} loading={start.isPending && start.variables === HISTORY_SKILLS.organize} disabled={start.isPending} onClick={() => { start.mutate(HISTORY_SKILLS.organize); }}>
            {t("organize.organize")}
          </Button>
          <Button variant="default" leftSection={<IconArchive size={16} />} loading={start.isPending && start.variables === HISTORY_SKILLS.cleanup} disabled={start.isPending} onClick={() => { start.mutate(HISTORY_SKILLS.cleanup); }}>
            {t("organize.cleanup")}
          </Button>
        </Group>
        {failure !== null && (
          <Alert color="red" variant="light" role="alert">
            {failure}
          </Alert>
        )}
      </Stack>
    </Paper>
  );
};
