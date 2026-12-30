import { SHARING_PATHS, type TakeOutRequest, type TakeOutStarted } from "@contracts/sharing";
import { NAMESPACES } from "@core/constants";
import { Button, Stack, Text } from "@mantine/core";
import { sendJson } from "@shared/api/client";
import { useFailureText } from "@shared/api/failure";
import { fillPath } from "@shared/api/paths";
import { useChatPanel } from "@shared/chat/panel";
import { useStartingSeat } from "@shared/chat/use-project-session";
import { IconGitCommit } from "@tabler/icons-react";
import { useMutation } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";

/** Opens a conversation with an agent whose task is to take these files out of Git. It shows what it would change and waits for the person's yes. */
export const TakeOutOfGit = ({ projectId, files }: Readonly<{ projectId: string; files: readonly string[] }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const { t: tChat } = useTranslation(NAMESPACES.chat);
  const failureText = useFailureText();
  const panel = useChatPanel();
  const seatFor = useStartingSeat();
  const start = useMutation({
    mutationFn: async () => {
      const seat = await seatFor();
      if (seat === null) throw new Error(t("needsAgent"));
      const { sessionId } = await sendJson<TakeOutStarted>(fillPath(SHARING_PATHS.takeOut, { projectId }), "POST", { ...seat, files, title: tChat("purpose.untrack") } satisfies TakeOutRequest);
      panel.open({ sessionId });
    },
  });
  return (
    <Stack gap={4} align="flex-start">
      <Button size="xs" variant="light" leftSection={<IconGitCommit size={14} aria-hidden />} loading={start.isPending} disabled={files.length === 0} onClick={() => { start.mutate(); }}>
        {t("sharing.takeOut")}
      </Button>
      {start.error !== null && <Text size="sm" c="red" role="alert">{failureText(start.error)}</Text>}
    </Stack>
  );
};
