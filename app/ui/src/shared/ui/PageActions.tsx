import { ActionIcon, type ActionIconProps, Anchor, Button, type ButtonProps, Group, Menu, Text, Tooltip } from "@mantine/core";
import { IconDots, IconInfoCircle, IconPlus } from "@tabler/icons-react";
import { createContext, Fragment, type ReactNode, type Ref, useContext, useEffect, useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import bar from "./page-bar.module.css";
import { useCut } from "./use-cut";

/**
 * The frame's bar across the top of every page, in places from start to end: the page's name, its
 * sections, the tools for its list, the search, its menu of actions (the frame draws that one), and the button that adds.
 */
export interface PageBarSlots {
  readonly title: HTMLElement | null;
  readonly tools: HTMLElement | null;
  readonly sections: HTMLElement | null;
  readonly search: HTMLElement | null;
  /** The one thing the page adds, such as a plan or a schedule. */
  readonly primary: HTMLElement | null;
}

const NO_BAR: PageBarSlots = { title: null, tools: null, sections: null, search: null, primary: null };
const PageBarContext = createContext<PageBarSlots>(NO_BAR);
export const PageBarProvider = PageBarContext.Provider;

/** Puts `node` in one place of the frame's bar; without a bar, such as in a dialog, it stays where it is drawn. */
export const InPageBar = ({ slot, children }: Readonly<{ slot: keyof PageBarSlots; children: ReactNode }>) => {
  const target = useContext(PageBarContext)[slot];
  return target === null ? children : createPortal(children, target);
};

/** A note that says more than its button's name opens for a pointer, a finger and the keyboard alike. */
const SHOWS_FOR_ANYONE = { hover: true, focus: true, touch: true };

/** A note stays inside a phone's width. */
const NOTE_WIDTH = "min(460px, calc(100vw - 2rem))";

/** One entry of the page's menu of actions. */
interface PageMenuEntry {
  readonly label: string;
  readonly icon?: ReactNode;
  /** The heading the entry sits under, such as "Start a session"; entries without one come first. */
  readonly group?: string;
  /** Shown, but not to be pressed now, such as while it is already under way. */
  readonly disabled?: boolean;
  /** Takes something away for good: it stands last, set apart and in red. */
  readonly destructive?: boolean;
  readonly onClick: () => void;
}

/** Where pages add their actions: the frame keeps each one's latest entry, under an id, until the page leaves. */
interface PageMenuRegistry {
  readonly add: (id: string, read: () => PageMenuEntry) => () => void;
}

const PageMenuContext = createContext<PageMenuRegistry | null>(null);
export const PageMenuProvider = PageMenuContext.Provider;

/** The actions pages have added, read fresh each time the menu draws. */
export const usePageMenuRegistry = (): { registry: PageMenuRegistry; entries: () => readonly PageMenuEntry[]; count: number } => {
  const readers = useRef(new Map<string, () => PageMenuEntry>());
  const [count, setCount] = useState(0);
  const [registry] = useState<PageMenuRegistry>(() => ({
    add: (id, read) => {
      readers.current.set(id, read);
      setCount(readers.current.size);
      return () => {
        readers.current.delete(id);
        setCount(readers.current.size);
      };
    },
  }));
  return { registry, entries: () => [...readers.current.values()].map((read) => read()), count };
};

/**
 * One of the page's actions, as an entry in the bar's menu of actions. Without the frame, such as on a
 * screen drawn on its own, it is a plain button where the page draws it.
 */
export const PageAction = (entry: Readonly<PageMenuEntry>) => {
  const registry = useContext(PageMenuContext);
  const latest = useRef(entry);
  latest.current = entry;
  const id = useId();
  useEffect(() => registry?.add(id, () => latest.current), [registry, id]);
  if (registry !== null) return null;
  return (
    <Anchor component="button" type="button" disabled={entry.disabled === true} onClick={entry.onClick}>
      {entry.label}
    </Anchor>
  );
};

/** The page's main button in the bar, with its words, such as the one that starts a plan. */
export const PrimaryButton = ({ label, icon, ref, ...button }: Readonly<Omit<ButtonProps, "children"> & { label: string; icon: ReactNode; onClick?: () => void; ref?: Ref<HTMLButtonElement> }>) => (
  <Button ref={ref} size="sm" radius="xl" leftSection={icon} classNames={{ root: bar.primary, section: bar.primaryIcon, label: bar.primaryLabel }} {...button}>
    {label}
  </Button>
);

/** A link beside the bar's button; on a phone only its icon shows, so the page's name keeps its room. */
export const SecondLink = ({ label, icon, to }: Readonly<{ label: string; icon: ReactNode; to: string }>) => (
  <Button component={Link} to={to} size="sm" radius="xl" variant="default" leftSection={icon} aria-label={label} title={label} classNames={{ root: bar.second, section: bar.secondIcon, label: bar.secondLabel }}>
    {label}
  </Button>
);

/** The button that adds something to a page: a plus on every page, named on hover and to a screen reader. */
export const AddButton = ({ label, icon = <IconPlus size={18} />, ref, ...button }: Readonly<Omit<ActionIconProps, "children"> & { label: string; icon?: ReactNode; onClick?: () => void; ref?: Ref<HTMLButtonElement> }>) => (
  <Tooltip label={label}>
    <ActionIcon ref={ref} variant="filled" size={36} radius="xl" aria-label={label} {...button}>
      {icon}
    </ActionIcon>
  </Tooltip>
);

/** The one thing a page adds, as a button in the bar rather than an entry of its menu. */
export const PagePrimary = (button: Readonly<{ label: string; icon?: ReactNode; loading?: boolean; onClick: () => void }>) => (
  <InPageBar slot="primary">
    <AddButton {...button} />
  </InPageBar>
);

/** The entries in their groups, the ungrouped ones first, each group under its heading, and what takes something away last. */
const groupsOf = (all: readonly PageMenuEntry[]): readonly { name: string | undefined; entries: readonly PageMenuEntry[] }[] => {
  const entries = all.filter((entry) => entry.destructive !== true);
  const destructive = all.filter((entry) => entry.destructive === true);
  const groups = new Map<string | undefined, PageMenuEntry[]>([[undefined, []]]);
  for (const entry of entries) {
    const group = groups.get(entry.group) ?? [];
    group.push(entry);
    groups.set(entry.group, group);
  }
  const named: readonly (readonly [string | undefined, readonly PageMenuEntry[]])[] = [...groups, [undefined, destructive]];
  return named.filter(([, members]) => members.length > 0).map(([name, members]) => ({ name, entries: members }));
};

/** The page's actions behind one round button in the bar, grouped under their headings. */
export const PageMenu = ({ entries }: Readonly<{ entries: () => readonly PageMenuEntry[] }>) => {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  return (
    <Menu position="bottom-end" width={280} shadow="md" radius="lg" opened={open} onChange={setOpen}>
      {/* The hint names the button; once its menu is open the menu says the rest, so the hint steps aside. */}
      <Tooltip label={t("moreActions")} disabled={open}>
        <Menu.Target>
          <ActionIcon className={bar.round} variant="default" size={36} radius="xl" aria-label={t("moreActions")}>
            <IconDots size={18} />
          </ActionIcon>
        </Menu.Target>
      </Tooltip>
      <Menu.Dropdown>
        {groupsOf(entries()).map((group, index) => (
          <Fragment key={group.entries.map(({ label }) => label).join()}>
            {index > 0 && <Menu.Divider />}
            {group.name !== undefined && <Menu.Label>{group.name}</Menu.Label>}
            {group.entries.map((entry) => (
              <Menu.Item key={`${group.name ?? ""}-${entry.label}`} leftSection={entry.icon} disabled={entry.disabled === true} {...(entry.destructive === true ? { color: "red" } : {})} onClick={entry.onClick}>
                {entry.label}
              </Menu.Item>
            ))}
          </Fragment>
        ))}
      </Menu.Dropdown>
    </Menu>
  );
};

/** One step back up the path to a page, such as the project a shift belongs to. */
export interface PageCrumb {
  readonly label: string;
  readonly to: string;
}

interface HeadingProps {
  readonly name: string;
  /** The pages above this one, outermost first. */
  readonly trail?: readonly PageCrumb[];
  /** The page's state beside its name, such as a shift's. */
  readonly status?: ReactNode;
  /** What the page reads from or how it behaves, shown on hover or focus of an info mark beside the name. */
  readonly info?: ReactNode;
}

/** A page's name at the start of the bar, after the pages above it, with its state and an info mark. A name too long for the bar is shown whole at a touch. */
export const PageHeading = ({ name, trail = [], status, info }: Readonly<HeadingProps>) => {
  const { t } = useTranslation();
  const [watchName, isCut] = useCut();
  return (
    <InPageBar slot="title">
      <Group gap={6} wrap="nowrap" miw={0} data-page-name>
        {trail.map((crumb) => (
          <Fragment key={crumb.to}>
            <Anchor component={Link} to={crumb.to} className={bar.crumb} dir="auto" c="dimmed" fw={500} underline="hover" truncate>
              {crumb.label}
            </Anchor>
            <Text className={bar.slash} c="dimmed" fz="md" aria-hidden>
              /
            </Text>
          </Fragment>
        ))}
        <Tooltip label={name} disabled={!isCut} multiline maw={NOTE_WIDTH} position="bottom-start" withArrow events={SHOWS_FOR_ANYONE}>
          <Text key={name} ref={watchName} component="h1" className={bar.name} dir="auto" m={0} fz="lg" fw={600} truncate style={{ letterSpacing: "-0.01em" }}>
            {name}
          </Text>
        </Tooltip>
        {status !== undefined && status !== null && <div className={bar.status}>{status}</div>}
        {info !== undefined && info !== null && info !== false && (
          <Tooltip label={info} multiline maw={NOTE_WIDTH} style={{ overflowWrap: "anywhere" }} position="bottom-start" withArrow events={SHOWS_FOR_ANYONE}>
            <ActionIcon variant="subtle" color="gray" size="sm" radius="xl" aria-label={t("pageInfo")}>
              <IconInfoCircle size={16} />
            </ActionIcon>
          </Tooltip>
        )}
      </Group>
    </InPageBar>
  );
};
