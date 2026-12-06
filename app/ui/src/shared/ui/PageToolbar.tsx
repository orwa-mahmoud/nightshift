import { Group, SegmentedControl, Text, TextInput, VisuallyHidden } from "@mantine/core";
import { IconCards, IconLayoutList, IconSearch, IconTable } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import classes from "./surfaces.module.css";

export const LIST_VIEWS = { table: "table", cards: "cards", list: "list" } as const;
export type ListView = (typeof LIST_VIEWS)[keyof typeof LIST_VIEWS];

interface Props {
  /** A small name where it helps, such as a run or a plan; never a large page title. */
  readonly name?: string;
  readonly search?: { readonly value: string; readonly onChange: (value: string) => void };
  readonly filters?: ReactNode;
  readonly actions?: ReactNode;
  readonly view?: { readonly value: ListView; readonly onChange: (value: ListView) => void };
}

const VIEW_ICONS = { table: IconTable, cards: IconCards, list: IconLayoutList } as const;

/** A page's slim toolbar: search, filters, its own actions and the view switch. A page needing none has none. */
export const PageToolbar = ({ name, search, filters, actions, view }: Readonly<Props>) => {
  const { t } = useTranslation();
  if (name === undefined && search === undefined && filters === undefined && actions === undefined && view === undefined) return null;
  return (
    <Group className={classes.toolbar} justify="space-between" gap="sm" wrap="wrap" role="toolbar">
      <Group gap="sm" wrap="wrap">
        {name !== undefined && (
          <Text size="sm" fw={600}>
            {name}
          </Text>
        )}
        {search && (
          <TextInput
            size="xs"
            leftSection={<IconSearch size={14} />}
            placeholder={t("search.placeholder")}
            aria-label={t("search.placeholder")}
            value={search.value}
            onChange={(event) => search.onChange(event.currentTarget.value)}
          />
        )}
        {filters}
      </Group>
      <Group gap="sm" wrap="wrap">
        {actions}
        {view && (
          <SegmentedControl
            size="xs"
            aria-label={t("views.label")}
            value={view.value}
            onChange={(value) => view.onChange(value as ListView)}
            data={Object.values(LIST_VIEWS).map((value) => {
              const Icon = VIEW_ICONS[value];
              return {
                value,
                label: (
                  <>
                    <Icon size={14} aria-hidden />
                    <VisuallyHidden>{t(`views.${value}`)}</VisuallyHidden>
                  </>
                ),
              };
            })}
          />
        )}
      </Group>
    </Group>
  );
};
