import { Group, Paper, Stack, Text } from "@mantine/core";
import type { ReactNode } from "react";
import { useId } from "react";
import classes from "./approval.module.css";

interface Props {
  /** The kind of thing asked, such as a change to the records or the agent's own permission. */
  readonly icon: ReactNode;
  readonly covers: string;
  readonly children: ReactNode;
  /** The answers, the one that changes nothing first. */
  readonly answers: ReactNode;
  readonly foot?: ReactNode;
  readonly testId: string;
}

/** What an agent waits on the person for, inside the conversation that asks: what it covers, what is asked, and the answers. */
export const AskFrame = ({ icon, covers, children, answers, foot, testId }: Readonly<Props>) => {
  const label = useId();
  return (
    <Paper component="section" aria-labelledby={label} className={classes.card} radius="md" p="md" data-testid={testId}>
      <Stack gap="sm">
        <Group gap={6} wrap="nowrap" className={classes.covers}>
          {icon}
          <Text id={label} size="xs" fw={600}>{covers}</Text>
        </Group>
        {children}
        <Group gap="xs" className={classes.answers}>{answers}</Group>
        {foot}
      </Stack>
    </Paper>
  );
};
