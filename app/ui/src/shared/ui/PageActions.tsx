import { ActionIcon, Button, Group, Popover, Stack, Text, Tooltip } from "@mantine/core";
import { IconChevronDown, IconInfoCircle } from "@tabler/icons-react";
import { createContext, type ReactNode, useContext, useState } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import classes from "./surfaces.module.css";
import page from "./page.module.css";

/** Where the frame floats a page's actions. Without one, they sit where the page renders them. */
const PageActionsSlot = createContext<HTMLElement | null>(null);
export const PageActionsSlotProvider = PageActionsSlot.Provider;

const useFloat = (node: ReactNode): ReactNode => {
  const slot = useContext(PageActionsSlot);
  return slot === null ? node : createPortal(node, slot);
};

interface ActionProps {
  readonly label: string;
  readonly icon?: ReactNode;
  readonly onClick: () => void;
}

/** A page's one main action, as a labelled button floating in the corner: one click does it. */
export const PageAction = ({ label, icon, onClick }: Readonly<ActionProps>) =>
  useFloat(
    <Button className={classes.glass} variant="default" radius="xl" leftSection={icon} onClick={onClick}>
      {label}
    </Button>,
  );

interface MenuProps {
  readonly label: string;
  readonly icon?: ReactNode;
  /** The choices, or a function given the panel's close for a choice that leaves it. */
  readonly children: ReactNode | ((close: () => void) => ReactNode);
}

/** A page's actions that need a choice first: a labelled button that opens them in a panel. */
export const PageActions = ({ label, icon, children }: Readonly<MenuProps>) => {
  const [opened, setOpened] = useState(false);
  const close = () => { setOpened(false); };
  return useFloat(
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
    </Popover>,
  );
};

interface TitleProps {
  readonly name: string;
  /** The page's state beside its name, such as a run's. */
  readonly status?: ReactNode;
  /** One quiet line under the name: what the page holds, or a run's window and crew. */
  readonly subtitle?: ReactNode;
  /** A control level with the name at the far side, such as the page's view switch. */
  readonly aside?: ReactNode;
}

/** A page's own name and state, as plain text at the top of its content, beside its floating actions. */
export const PageTitle = ({ name, status, subtitle, aside }: Readonly<TitleProps>) => (
  <div className={page.header} data-page-title>
    <Stack gap={2}>
      <Group gap="sm" wrap="wrap">
        <Text fz={22} fw={600} style={{ letterSpacing: "-0.01em" }}>
          {name}
        </Text>
        {status}
      </Group>
      {subtitle !== undefined && (
        <Text size="sm" c="dimmed" component="div">
          {subtitle}
        </Text>
      )}
    </Stack>
    {aside}
  </div>
);

interface NameProps {
  readonly name: string;
  /** What the page reads from or how it behaves, shown on hover or focus of an info mark beside the name. */
  readonly info?: ReactNode | undefined;
}

/** A page's name, small, at the start of its controls row: in a list's toolbar, or in a row of its own. */
export const PageName = ({ name, info }: Readonly<NameProps>) => {
  const { t } = useTranslation();
  return (
    <Group gap={4} wrap="nowrap" data-page-name>
      <Text component="h1" m={0} fz={18} fw={600} style={{ letterSpacing: "-0.01em", whiteSpace: "nowrap" }}>
        {name}
      </Text>
      {info !== undefined && info !== null && info !== false && (
        <Tooltip label={info} multiline maw={460} position="bottom-start" withArrow>
          <ActionIcon variant="subtle" color="gray" size="sm" radius="xl" aria-label={t("pageInfo")}>
            <IconInfoCircle size={16} />
          </ActionIcon>
        </Tooltip>
      )}
    </Group>
  );
};

/** A page's controls row when no list carries its name: the name, then the page's own controls at the far side. */
export const PageRow = ({ name, info, aside }: Readonly<NameProps & { aside?: ReactNode }>) => (
  <div className={page.header} data-page-title>
    <PageName name={name} info={info} />
    {aside}
  </div>
);
