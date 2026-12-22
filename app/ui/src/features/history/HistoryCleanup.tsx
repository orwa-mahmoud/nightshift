import { ACTION_KINDS } from "@contracts/catalog";
import { SESSION_PURPOSES } from "@contracts/chat";
import { SHIFT_PLACES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Checkbox, Group, Stack, Text } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useProjectSession } from "@shared/chat/use-project-session";
import { useProjectShifts } from "@shared/decisions/ask-owner";
import { Dialog } from "@shared/ui/Dialog";
import { PageAction } from "@shared/ui/PageActions";
import { IconSparkles } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

/** The two skills that look after a project's filed history: one summarizes it and keeps every original, the other then deletes the originals the person says yes to. */
export const HISTORY_SKILLS = { organize: "organize-history", cleanup: "history-cleanup" } as const;
export type HistorySkill = (typeof HISTORY_SKILLS)[keyof typeof HISTORY_SKILLS];

/**
 * Summarize history, beside the Archive it reads: it starts a conversation that summarizes the filed
 * shifts for History. Every original stays unless the person asks for the deletion here, and the agent
 * then names the exact files and waits for a yes. Nothing runs until Start.
 */
export const HistoryCleanup = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const { t: tCommon } = useTranslation();
  const { start, failure } = useProjectSession(projectId, SESSION_PURPOSES.review, t("cleanup.needsAgent"));
  const messageOf = (skill: HistorySkill): string => t(`cleanup.message.${skill}`);
  const [opened, setOpened] = useState(false);
  const [deletes, setDeletes] = useState(false);
  const shifts = useProjectShifts(projectId);
  // Until the shifts are read, or when they cannot be, the agent finds out for itself.
  const nothingFiled = shifts.data !== undefined && !shifts.data.shifts.some((shift) => shift.place === SHIFT_PLACES.filed);
  const close = () => {
    setOpened(false);
    setDeletes(false);
  };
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
      isAvailable: () => !nothingFiled,
      run: async (args) => {
        const skill = Object.values(HISTORY_SKILLS).find((candidate) => candidate === args.skill);
        if (skill === undefined) throw new Error(`skill is one of ${Object.values(HISTORY_SKILLS).join(", ")}`);
        return { sessionId: await start.mutateAsync(messageOf(skill)) };
      },
    }),
    [projectId, start.mutateAsync, nothingFiled],
  );
  return (
    <>
      <PageAction label={t("cleanup.title")} icon={<IconSparkles size={16} />} onClick={() => { setOpened(true); }} />
      <Dialog opened={opened} onClose={close} title={t("cleanup.title")}>
        <Stack gap="md" data-testid="history-cleanup">
          <Text size="sm">{t("cleanup.about")}</Text>
          <Checkbox label={t("cleanup.delete")} description={t("cleanup.deleteHint")} checked={deletes} onChange={(event) => { setDeletes(event.currentTarget.checked); }} />
          {nothingFiled && (
            <Alert color="orange" variant="light">
              {t("cleanup.nothingFiled")}
            </Alert>
          )}
          {failure !== null && (
            <Alert color="red" variant="light" role="alert">
              {failure}
            </Alert>
          )}
          <Group justify="flex-end" gap="xs">
            <Button variant="default" onClick={close}>
              {tCommon("actions.cancel")}
            </Button>
            <Button loading={start.isPending} disabled={nothingFiled} onClick={() => { start.mutate(messageOf(deletes ? HISTORY_SKILLS.cleanup : HISTORY_SKILLS.organize), { onSuccess: close }); }}>
              {t("cleanup.start")}
            </Button>
          </Group>
        </Stack>
      </Dialog>
    </>
  );
};
