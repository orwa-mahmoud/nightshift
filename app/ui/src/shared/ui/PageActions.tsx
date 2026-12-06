import { ActionIcon, Anchor, Button, Group, Popover, Stack, Text, Tooltip } from "@mantine/core";
import { IconChevronDown, IconInfoCircle } from "@tabler/icons-react";
import { createContext, Fragment, type ReactNode, useContext, useState } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import classes from "./surfaces.module.css";

/**
 * The frame's bar across the top of every page, in four places from start to end: the page's name,
 * the tools for its list, its sections, and its actions.
 */
export interface PageBarSlots {
  readonly title: HTMLElement | null;
  readonly tools: HTMLElement | null;
  readonly sections: HTMLElement | null;
  readonly actions: HTMLElement | null;
}

const NO_BAR: PageBarSlots = { title: null, tools: null, sections: null, actions: null };
const PageBarContext = createContext<PageBarSlots>(NO_BAR);
export const PageBarProvider = PageBarContext.Provider;

/** Puts `node` in one place of the frame's bar; without a bar, such as in a drawer, it stays where it is drawn. */
export const InPageBar = ({ slot, children }: Readonly<{ slot: keyof PageBarSlots; children: ReactNode }>) => {
  const target = useContext(PageBarContext)[slot];
  return target === null ? children : createPortal(children, target);
};

interface ActionProps {
  readonly label: string;
  readonly icon?: ReactNode;
  readonly onClick: () => void;
}

/** A page's one main action, as a labelled button at the end of the bar: one click does it. */
export const PageAction = ({ label, icon, onClick }: Readonly<ActionProps>) => (
  <InPageBar slot="actions">
    <Button className={classes.glass} variant="default" radius="xl" leftSection={icon} onClick={onClick}>
      {label}
    </Button>
  </InPageBar>
);

interface MenuProps {
  readonly label: string;
  readonly icon?: ReactNode;
  /** The choices, or a function given the panel's close for a choice that leaves it. */
  readonly children: ReactNode | ((close: () => void) => ReactNode);
}

/** A page's actions that need a choice first: a labelled button at the end of the bar that opens them in a panel. */
export const PageActions = ({ label, icon, children }: Readonly<MenuProps>) => {
  const [opened, setOpened] = useState(false);
  const close = () => { setOpened(false); };
  return (
    <InPageBar slot="actions">
      <Popover opened={opened} onChange={setOpened} position="bottom-end" width={300} shadow="md" radius="md">
        <Popover.Target>
          <Button
            className={classes.glass}
            variant="default"
            radius="xl"
            leftSection={icon}
            rightSection={<IconChevronDown size={14} />}
            aria-expanded={opened}
            onClick={() => { setOpened((open) => !open); }}
          >
            {label}
          </Button>
        </Popover.Target>
        <Popover.Dropdown className={classes.solid}>
          <Stack gap="xs">{typeof children === "function" ? children(close) : children}</Stack>
        </Popover.Dropdown>
      </Popover>
    </InPageBar>
  );
};

/** One step back up the path to a page, such as the project a run belongs to. */
export interface PageCrumb {
  readonly label: string;
  readonly to: string;
}

interface HeadingProps {
  readonly name: string;
  /** The pages above this one, outermost first. */
  readonly trail?: readonly PageCrumb[];
  /** The page's state beside its name, such as a run's. */
  readonly status?: ReactNode;
  /** What the page reads from or how it behaves, shown on hover or focus of an info mark beside the name. */
  readonly info?: ReactNode;
}

/** A page's name at the start of the bar, after the pages above it, with its state and an info mark. */
export const PageHeading = ({ name, trail = [], status, info }: Readonly<HeadingProps>) => {
  const { t } = useTranslation();
  return (
    <InPageBar slot="title">
      <Group gap={6} wrap="nowrap" miw={0} data-page-name>
        {trail.map((crumb) => (
          <Fragment key={crumb.to}>
            <Anchor component={Link} to={crumb.to} c="dimmed" fz={15} fw={500} underline="hover" style={{ whiteSpace: "nowrap" }}>
              {crumb.label}
            </Anchor>
            <Text c="dimmed" fz={15} aria-hidden>
              /
            </Text>
          </Fragment>
        ))}
        <Text component="h1" m={0} fz={16} fw={600} truncate style={{ letterSpacing: "-0.01em" }}>
          {name}
        </Text>
        {status}
        {info !== undefined && info !== null && info !== false && (
          <Tooltip label={info} multiline maw={460} position="bottom-start" withArrow>
            <ActionIcon variant="subtle" color="gray" size="sm" radius="xl" aria-label={t("pageInfo")}>
              <IconInfoCircle size={16} />
            </ActionIcon>
          </Tooltip>
        )}
      </Group>
    </InPageBar>
  );
};
