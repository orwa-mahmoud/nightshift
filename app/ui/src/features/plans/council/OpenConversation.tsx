import type { CouncilParticipant } from "@contracts/council";
import { SESSION_PURPOSES } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { Button } from "@mantine/core";
import { useChatPanel } from "@shared/chat/panel";
import { IconMessages } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";

/** Opens the plan conversation behind a participant in the chat panel. */
export const OpenConversation = ({ projectId, participant }: Readonly<{ projectId: string; participant: CouncilParticipant }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const panel = useChatPanel();
  return (
    <Button size="compact-xs" variant="light" leftSection={<IconMessages size={14} />} onClick={() => { panel.open({ sessionId: participant.sessionId, purpose: SESSION_PURPOSES.plan, projectId }); }}>
      {t("council.participants.open")}
    </Button>
  );
};
