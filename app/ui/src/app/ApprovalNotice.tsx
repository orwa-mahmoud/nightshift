import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { inOwnOrder } from "@core/direction";
import { SESSIONS_PAGE_PATHS } from "@features/chat/paths";
import { Button, Group, Paper, Text } from "@mantine/core";
import { useWaitingSessions } from "@shared/approval/asks";
import { useSessions } from "@shared/chat/api";
import { useChatPanel } from "@shared/chat/panel";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconMessageQuestion } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { useMatch } from "react-router";
import classes from "./frame/frame.module.css";

/**
 * Says that an agent waits for the person in a conversation that is not on screen, and opens it at
 * the question. It covers nothing, takes no focus, and leaves once the conversation shows or is answered.
 */
export const ApprovalNotice = () => {
  const { t } = useTranslation(NAMESPACES.approval);
  const panel = useChatPanel();
  const sessions = useSessions();
  const onPage = useMatch(SESSIONS_PAGE_PATHS.session)?.params.sessionId ?? null;
  const beside = panel.opened ? panel.chats.map((chat) => chat.sessionId) : [];
  const shown = onPage === null ? beside : [onPage];
  const waiting = useWaitingSessions().filter((id) => !shown.includes(id));
  const [first] = waiting;
  if (first === undefined) return null;
  const title = sessions.data?.sessions.find((session) => session.id === first)?.title;
  return (
    <Paper role="status" className={classNames(surfaces.glass, classes.notice)} px="md" py="xs" radius="xl" data-at={shown.length === 0 ? "foot" : "top"} data-testid="approval-notice">
      <Group gap="sm" wrap="nowrap">
        <IconMessageQuestion size={18} aria-hidden style={{ flex: "none" }} />
        <Text size="sm" lineClamp={2} style={{ minWidth: 0 }}>
          {waiting.length === 1 && title !== undefined ? t("notice.one", { title: inOwnOrder(title) }) : t("notice.many", { count: waiting.length })}
        </Text>
        <Button size="compact-sm" style={{ flex: "none" }} onClick={() => { panel.open({ sessionId: first }); }}>
          {t("notice.open")}
        </Button>
      </Group>
    </Paper>
  );
};
