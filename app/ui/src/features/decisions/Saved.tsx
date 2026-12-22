import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Group, Paper, Stack, Text } from "@mantine/core";
import { decisionTitle } from "@shared/decisions/DecisionView";
import { type ProjectDecision, STATE_COLOURS } from "@shared/decisions/answer";
import { type WentTo, wentTo } from "@shared/decisions/went-to";
import { IconCheck } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import classes from "./saved.module.css";

/** A decision's state and name, with the plan or the draft that took it up. */
export const Came = ({ decision, to }: Readonly<{ decision: ProjectDecision; to: WentTo | null }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const title = decisionTitle(decision);
  return (
    <Group gap="xs" wrap="nowrap" align="flex-start" className={classes.came}>
      <Badge variant="light" color={STATE_COLOURS[decision.state]} style={{ flex: "none" }}>
        {t(`state.${decision.state}`)}
      </Badge>
      <Stack gap={0} miw={0}>
        {to?.title !== title && (
          <Text size="sm" lineClamp={2}>
            <bdi>{title}</bdi>
          </Text>
        )}
        {to !== null && (
          <Anchor component={Link} to={to.link} size="sm">
            <bdi>{to.title}</bdi>
          </Anchor>
        )}
        {to === null && decision.answer !== "" && (
          <Text size="xs" c="dimmed" lineClamp={2}>
            <bdi>{decision.answer}</bdi>
          </Text>
        )}
      </Stack>
    </Group>
  );
};

/** What the last answer came to, on a line of its own; `children` are what can be done about it. */
export const Saved = ({ decision, children }: Readonly<{ decision: ProjectDecision; children?: ReactNode }>) => (
  <Paper className={classes.saved} px="md" py="xs" radius="md" data-testid="decision-saved">
    <Group gap="sm" justify="space-between">
      <Group gap="xs" wrap="nowrap" align="flex-start" className={classes.came}>
        <IconCheck size={18} className={classes.tick} aria-hidden />
        <Came decision={decision} to={wentTo(decision)} />
      </Group>
      {children}
    </Group>
  </Paper>
);
