import { NAMESPACES } from "@core/constants";
import { ActionIcon, Box, Group, Stack, Text } from "@mantine/core";
import { useListFocus } from "@shared/hooks/use-list-focus";
import { withKeys } from "@shared/ui/keys";
import { IconArrowDown, IconArrowUp, IconTrash } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

const ICON = 14;

interface Props<T> {
  /** What the list is, for a screen reader. */
  readonly label: string;
  readonly items: readonly T[];
  /** What an item is called, for its buttons. */
  readonly nameOf: (item: T) => string;
  /** Whether the order counts, so a line can be moved. */
  readonly ordered: boolean;
  /** What a list without a line means. */
  readonly empty: string;
  readonly disabled: boolean;
  readonly onChange: (items: readonly T[]) => void;
  readonly renderLine: (item: T, index: number) => ReactNode;
  /** What adds a line. */
  readonly children: ReactNode;
}

/** A list a person changes line by line: each is taken off or moved with its buttons, and an empty list says what that means. */
export const ListLines = <T,>({ label, items, nameOf, ordered, empty, disabled, onChange, renderLine, children }: Props<T>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { list, askFocus } = useListFocus(disabled);
  const move = (index: number, by: number) => {
    const next = [...items];
    next.splice(index + by, 0, ...next.splice(index, 1));
    onChange(next);
  };
  const button = (said: string, icon: ReactNode, press: () => void, off = false) => (
    <ActionIcon size="sm" variant="subtle" color="gray" aria-label={said} title={said} disabled={disabled || off} onClick={press}>
      {icon}
    </ActionIcon>
  );
  return (
    <Stack gap={6} ref={list} tabIndex={-1} role="group" aria-label={label} data-testid="setting-list">
      {items.length === 0 && (
        <Text size="xs" c="dimmed">
          {empty}
        </Text>
      )}
      {withKeys(items, nameOf).map(({ key, item }, index) => {
        const name = nameOf(item);
        return (
          <Group key={key} gap={4} align="flex-start" wrap="nowrap" data-testid="setting-line">
            <Box style={{ flex: 1, minWidth: 0 }}>{renderLine(item, index)}</Box>
            {ordered && items.length > 1 && (
              <>
                {button(t("rules.list.up", { name }), <IconArrowUp size={ICON} />, () => { move(index, -1); }, index === 0)}
                {button(t("rules.list.down", { name }), <IconArrowDown size={ICON} />, () => { move(index, 1); }, index === items.length - 1)}
              </>
            )}
            {button(t("rules.list.remove", { name }), <IconTrash size={ICON} />, () => {
              askFocus();
              onChange(items.filter((_, at) => at !== index));
            })}
          </Group>
        );
      })}
      {children}
    </Stack>
  );
};
