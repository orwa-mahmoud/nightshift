import { NAMESPACES } from "@core/constants";
import { Anchor, Button, Group, Paper, Text } from "@mantine/core";
import { useChatPanel } from "@shared/chat/panel";
import surfaces from "@shared/ui/surfaces.module.css";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import type { AgentMove } from "../CatalogBridge";

/** Says which session moved the screen, and gives the person the screen back with one click. */
export const AgentMark = ({ move, onDone }: Readonly<{ move: AgentMove; onDone: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const navigate = useNavigate();
  const panel = useChatPanel();
  const by = move.by;
  return (
    <Paper
      role="status"
      className={surfaces.glass}
      px="md"
      py="xs"
      radius="xl"
      style={{ position: "fixed", bottom: 88, insetInlineStart: "50%", transform: "translateX(-50%)", zIndex: "var(--layer-agent-mark)" }}
      data-testid="agent-mark"
    >
      <Group gap="sm" wrap="nowrap">
        <Text size="sm">
          {by === null ? (
            t("marks.movedOutside")
          ) : (
            <Anchor component="button" type="button" size="sm" onClick={() => { panel.open({ sessionId: by.sessionId }); }}>
              {t("marks.moved", { title: by.title })}
            </Anchor>
          )}
        </Text>
        <Button
          size="compact-sm"
          variant="light"
          onClick={() => {
            void navigate(move.previous);
            onDone();
          }}
        >
          {t("marks.takeBack")}
        </Button>
        <Button size="compact-sm" variant="subtle" onClick={onDone}>
          {t("marks.dismiss")}
        </Button>
      </Group>
    </Paper>
  );
};
