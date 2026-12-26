import { inOwnOrder } from "@core/direction";
import { ActionIcon, Button, Group, Text } from "@mantine/core";
import { IconX } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import type { ListFilters } from "./active-filters";
import classes from "./active-filters.module.css";

/**
 * The line above a list that says what narrows it now: each filter in plain words with a way to let
 * go of it, then Clear all. A choice the page always needs is named and stays. With nothing left out
 * there is no line.
 */
export const ActiveFilters = ({ filters: { active, clear } }: Readonly<{ filters: ListFilters }>) => {
  const { t } = useTranslation();
  if (active.length === 0) return null;
  // Where no filter can go, as with a page's one required choice, there is nothing to clear from here.
  const clears = active.some((filter) => filter.remove !== undefined) ? clear : undefined;
  return (
    // A section holds the focus once the filter that had it is gone, so the next Tab reaches the next one.
    <Group component="section" gap={6} aria-label={t("tableTools.activeFilters")} data-testid="active-filters">
      {active.map(({ id, name, value, remove }) => (
        <span key={id} className={classes.filter} data-filter={id}>
          <Text span size="sm" className={classes.words}>
            {t("tableTools.activeFilter", { name, value: inOwnOrder(value) })}
          </Text>
          {remove !== undefined && (
            <ActionIcon size={24} radius="xl" variant="subtle" color="gray" aria-label={t("actions.clearOf", { name })} onClick={remove}>
              <IconX size={14} />
            </ActionIcon>
          )}
        </span>
      ))}
      {clears !== undefined && (
        <Button size="compact-sm" radius="xl" variant="subtle" onClick={clears}>
          {t("tableTools.clearAll")}
        </Button>
      )}
    </Group>
  );
};
