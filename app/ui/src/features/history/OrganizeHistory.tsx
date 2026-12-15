import { ACTION_KINDS } from "@contracts/catalog";
import { SESSION_PURPOSES } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, Paper, Stack, Text } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useProjectSession } from "@shared/chat/use-project-session";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconArchive, IconSparkles } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";

/** The two ways to look after a project's filed history, each its own skill: one organizes and keeps every original, the other organizes and then deletes on the person's yes. */
export const HISTORY_SKILLS = { organize: "organize-history", cleanup: "history-cleanup" } as const;
export type HistorySkill = (typeof HISTORY_SKILLS)[keyof typeof HISTORY_SKILLS];

/**
 * Organize History and History Cleanup, side by side with what each does and how they differ from
 * Archive, Cleaner and Doctor. Either starts a conversation that follows its skill; nothing runs
 * until then, and organizing never deletes.
 */
export const OrganizeHistory = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const { start, failure } = useProjectSession(projectId, SESSION_PURPOSES.review, t("organize.needsAgent"));
  const messageOf = (skill: HistorySkill): string => t(`organize.message.${skill}`);
  const startsWith = (skill: HistorySkill): boolean => start.isPending && start.variables === messageOf(skill);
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
        return { sessionId: await start.mutateAsync(messageOf(skill)) };
      },
    }),
    [projectId, start.mutateAsync],
  );
  return (
    <Paper p="md" radius="lg" className={surfaces.solid} data-testid="organize-history">
      <Stack gap="sm">
        <Text fw={600}>{t("organize.title")}</Text>
        <Text size="sm" c="dimmed">
          {t("organize.differences")}
        </Text>
        <Group gap="xs">
          <Button leftSection={<IconSparkles size={16} />} loading={startsWith(HISTORY_SKILLS.organize)} disabled={start.isPending} onClick={() => { start.mutate(messageOf(HISTORY_SKILLS.organize)); }}>
            {t("organize.organize")}
          </Button>
          <Button variant="default" leftSection={<IconArchive size={16} />} loading={startsWith(HISTORY_SKILLS.cleanup)} disabled={start.isPending} onClick={() => { start.mutate(messageOf(HISTORY_SKILLS.cleanup)); }}>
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
