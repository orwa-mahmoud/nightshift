import { NAMESPACES } from "@core/constants";
import { classNames } from "@core/class-names";
import { ActionIcon, Button, Group, Text } from "@mantine/core";
import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import { IconChevronUp, IconPencil, IconPlus, type Icon } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import classes from "./item-parts.module.css";

const ICON = 14;

/** One thing an item says beside what to build: its name, what it says, and the pencil that opens it where it stands. Open, its fields say it. */
export const ItemLine = ({ icon: Mark, label, about, part, opened, onOpen, says, children }: Readonly<{
  icon: Icon;
  label: string;
  /** The item it belongs to, for who hears the button alone. */
  about: string;
  part: string;
  opened: boolean;
  /** Left out where it can only be read. */
  onOpen?: ((opened: boolean) => void) | undefined;
  says: ReactNode;
  /** What changes it, under the line while it is open. */
  children?: ReactNode;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const change = useOpenerFocus(opened);
  const action = opened ? tCommon("actions.close") : t("changeRoles");
  return (
    <div className={classNames(classes.line, opened ? classes.opened : "")} data-testid="item-line" data-part={part}>
      <div className={classes.name}>
        <Mark size={ICON} aria-hidden />
        <Text size={opened ? "sm" : "xs"} {...(opened ? { fw: 600, c: "var(--mantine-color-text)" } : { c: "dimmed" })}>{label}</Text>
      </div>
      {!opened && <div className={classes.says}>{says}</div>}
      {onOpen !== undefined && (
        <ActionIcon ref={change} variant="subtle" size="sm" className={classes.change} aria-expanded={opened} aria-label={`${action}: ${label}, ${about}`} title={`${action}: ${label}`} onClick={() => { onOpen(!opened); }}>
          {opened ? <IconChevronUp size={ICON} /> : <IconPencil size={ICON} />}
        </ActionIcon>
      )}
      {opened && <div className={classes.editor}>{children}</div>}
    </div>
  );
};

/** What an item can still be given, each a button that opens it. */
export const AddParts = ({ parts, about }: Readonly<{ parts: readonly { readonly part: string; readonly icon: Icon; readonly label: string; readonly pending?: boolean; readonly onAdd: () => void }[]; /** The item they are added to, for who hears a button alone; left out inside its own form. */ about?: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  if (parts.length === 0) return null;
  return (
    <Group gap={6} role="group" aria-label={t("item.addParts")} data-testid="add-parts">
      {parts.map(({ part, label, pending = false, onAdd }) => (
        <Button key={part} size="compact-xs" radius="xl" variant="default" leftSection={<IconPlus size={12} />} loading={pending} {...(about === undefined ? {} : { "aria-label": `${t("item.add", { part: label })}: ${about}` })} data-part={part} onClick={onAdd}>
          {label}
        </Button>
      ))}
    </Group>
  );
};
