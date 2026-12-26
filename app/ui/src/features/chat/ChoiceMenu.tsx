import { Popover, Tooltip, UnstyledButton } from "@mantine/core";
import { RELEASES_FOCUS } from "@shared/ui/releases-focus";
import { IconChevronDown } from "@tabler/icons-react";
import type { ReactNode } from "react";
import classes from "./chat.module.css";

/**
 * A choice of the conversation as one sign and an arrow. What is chosen is said in words when it is
 * pointed at and to a screen reader, and shown with the other choices once it is open.
 */
export const ChoiceMenu = ({ sign, says, width, testId, opened, onChange, children }: Readonly<{
  sign: ReactNode;
  says: string;
  width: number;
  testId: string;
  /** Whether it is open, where something in it closes it; without this it opens and closes by itself. */
  opened?: boolean;
  onChange?: (opened: boolean) => void;
  children: ReactNode;
}>) => (
  <Popover position="top-start" shadow="md" width={width} trapFocus {...RELEASES_FOCUS} {...(opened === undefined ? {} : { opened })} {...(onChange === undefined ? {} : { onChange })}>
    <Tooltip label={says} position="bottom">
      <Popover.Target>
        <UnstyledButton className={classes.choice} aria-label={says} data-testid={testId} {...(opened === undefined ? {} : { onClick: () => { onChange?.(!opened); } })}>
          {sign}
          <IconChevronDown size={12} aria-hidden />
        </UnstyledButton>
      </Popover.Target>
    </Tooltip>
    <Popover.Dropdown data-testid={`${testId}-menu`}>{children}</Popover.Dropdown>
  </Popover>
);
