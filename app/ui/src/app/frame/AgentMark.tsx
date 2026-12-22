import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { inOwnOrder } from "@core/direction";
import { Anchor, Button, Group, Paper, Text } from "@mantine/core";
import { useChatPanel } from "@shared/chat/panel";
import surfaces from "@shared/ui/surfaces.module.css";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import type { AgentMove } from "../CatalogBridge";
import classes from "./frame.module.css";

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
      className={classNames(surfaces.glass, classes.moved)}
      px="md"
      py="xs"
      radius="xl"
      data-testid="agent-mark"
      onMouseEnter={() => { setHeld(true); }}
      onMouseLeave={() => { setHeld(false); }}
      onFocus={() => { setHeld(true); }}
      onBlur={() => { setHeld(false); }}
    >
      {/* The words keep a line of their own where the two buttons leave them no room. */}
      <Group gap="xs" justify="center">
        {by === null ? (
          <Text size="sm">{t("marks.movedOutside")}</Text>
        ) : (
          <Anchor component="button" type="button" size="sm" ta="start" onClick={() => { panel.open({ sessionId: by.sessionId }); }}>
            <Text span inherit lineClamp={2}>{t("marks.moved", { title: inOwnOrder(by.title) })}</Text>
          </Anchor>
        )}
        <Group gap="xs" wrap="nowrap">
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
      </Group>
    </Paper>
  );
};
