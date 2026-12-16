import { NAMESPACES } from "@core/constants";
import { Anchor, Button, Group, Paper, Text } from "@mantine/core";
import { useChatPanel } from "@shared/chat/panel";
import surfaces from "@shared/ui/surfaces.module.css";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import type { AgentMove } from "../CatalogBridge";

/** How long the mark stays on its own. The browser's back button gives the screen back after it too. */
const STAYS_MS = 12_000;

/** Says which session moved the screen, and gives the person the screen back with one click. It leaves by itself, but not while it is pointed at or focused. */
export const AgentMark = ({ move, onDone }: Readonly<{ move: AgentMove; onDone: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const navigate = useNavigate();
  const panel = useChatPanel();
  const by = move.by;
  const [held, setHeld] = useState(false);
  useEffect(() => {
    if (held) return undefined;
    const timer = window.setTimeout(onDone, STAYS_MS);
    return () => { window.clearTimeout(timer); };
  }, [held, move, onDone]);
  return (
    <Paper
      role="status"
      className={surfaces.glass}
      px="md"
      py="xs"
      radius="xl"
      style={{ position: "fixed", bottom: 88, insetInlineStart: "50%", transform: "translateX(-50%)", zIndex: "var(--layer-agent-mark)" }}
      data-testid="agent-mark"
      onMouseEnter={() => { setHeld(true); }}
      onMouseLeave={() => { setHeld(false); }}
      onFocus={() => { setHeld(true); }}
      onBlur={() => { setHeld(false); }}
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
