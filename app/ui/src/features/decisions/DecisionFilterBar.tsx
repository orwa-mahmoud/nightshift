import { DECISION_SORTS, DECISION_STATES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Badge, Button, Chip, Group, Popover, Select, SimpleGrid, Stack, TextInput, Tooltip } from "@mantine/core";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { IconArrowDown, IconArrowUp, IconFilter, IconLayoutGrid, IconSearch, IconTable, IconX } from "@tabler/icons-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import styles from "./decisions.module.css";
import { DEFAULT_FILTERS, type DecisionFilters, GROUPS, narrowedBy, STATE_CHOICES, VIEWS } from "./filters";

/** What each narrowing filter can be set to, from the decisions there are. */
export interface FilterOptions {
  readonly projects: readonly { readonly value: string; readonly label: string }[];
  readonly runs: readonly string[];
  readonly items: readonly string[];
  readonly people: readonly string[];
}

/** How long the search box waits after the last key before it asks. */
const SEARCH_PAUSE_MS = 250;

const VIEW_ICONS = { cards: <IconLayoutGrid size={16} />, table: <IconTable size={16} /> } as const;

/** The filters about an answer, let go of when only open decisions show. */
const NO_ANSWER = { by: "", answeredFrom: "", answeredTo: "" } as const;

interface Props {
  readonly filters: DecisionFilters;
  readonly onChange: (change: Partial<DecisionFilters>) => void;
  readonly onClear: () => void;
  readonly options: FilterOptions;
  /** Whether the list spans projects, so a project can be chosen and grouped by. */
  readonly showProject: boolean;
}

/**
 * The Decisions page's controls: the state first, then the words to find, the narrowing filters,
 * the order, the grouping and the layout. Every choice goes to the page's address.
 */
export const DecisionFilterBar = ({ filters, onChange, onClear, options, showProject }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const [words, setWords] = useState(filters.words);
  // The box follows the address when that changes under it: Back, a link, or Clear.
  useEffect(() => { setWords(filters.words); }, [filters.words]);
  useEffect(() => {
    if (words === filters.words) return undefined;
    const waiting = setTimeout(() => { onChange({ words }); }, SEARCH_PAUSE_MS);
    return () => { clearTimeout(waiting); };
  }, [words, filters.words, onChange]);
  const narrowed = narrowedBy(filters);
  const changed = (Object.keys(DEFAULT_FILTERS) as (keyof DecisionFilters)[]).some((name) => name !== "view" && filters[name] !== DEFAULT_FILTERS[name]);
  const pick = (name: "run" | "item" | "by" | "project", choices: readonly (string | { readonly value: string; readonly label: string })[]) => (
    <Select
      label={t(`filters.${name}`)}
      placeholder={t("filters.any")}
      data={[...choices]}
      value={filters[name] === "" ? null : filters[name]}
      onChange={(value) => {
        // A run belongs to a project and an item to a run, so a wider choice lets go of the narrower ones.
        onChange({ [name]: value ?? "", ...(name === "project" ? { run: "", item: "" } : {}), ...(name === "run" ? { item: "" } : {}) });
      }}
      clearable
      searchable
      comboboxProps={{ withinPortal: false }}
    />
  );
  const day = (name: "parkedFrom" | "parkedTo" | "answeredFrom" | "answeredTo") => (
    <TextInput type="date" label={t(`filters.${name}`)} value={filters[name]} onChange={(event) => { onChange({ [name]: event.currentTarget.value }); }} />
  );
  return (
    <Stack gap="sm" data-testid="decision-filters">
      <Chip.Group value={filters.state} onChange={(value) => { onChange({ state: value, ...(value === DECISION_STATES.open ? NO_ANSWER : {}) }); }}>
        <Group gap={6} role="group" aria-label={t("filters.state")}>
          {STATE_CHOICES.map((state) => (
            <Chip key={state} value={state} size="sm" variant="light">
              {t(`state.${state}`)}
            </Chip>
          ))}
        </Group>
      </Chip.Group>
      <Group gap="xs" align="flex-end" wrap="wrap">
        <TextInput
          aria-label={t("filters.search")}
          placeholder={t("filters.search")}
          leftSection={<IconSearch size={16} />}
          value={words}
          onChange={(event) => { setWords(event.currentTarget.value); }}
          style={{ flex: "1 1 14rem" }}
        />
        <Popover position="bottom-end" withinPortal={false} trapFocus>
          <Popover.Target>
            <Button variant="default" leftSection={<IconFilter size={16} />} rightSection={narrowed > 0 ? <Badge size="sm" circle>{narrowed}</Badge> : undefined}>
              {t("filters.more")}
            </Button>
          </Popover.Target>
          <Popover.Dropdown>
            <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="sm" w={{ base: 260, sm: 460 }}>
              {showProject && <div className={styles.wide}>{pick("project", options.projects)}</div>}
              {pick("run", options.runs)}
              {pick("item", options.items)}
              {day("parkedFrom")}
              {day("parkedTo")}
              {/* An open decision has no answer, so who and when are asked only of the others. */}
              {filters.state !== DECISION_STATES.open && (
                <>
                  <div className={styles.wide}>{pick("by", options.people)}</div>
                  {day("answeredFrom")}
                  {day("answeredTo")}
                </>
              )}
            </SimpleGrid>
          </Popover.Dropdown>
        </Popover>
        <Select
          aria-label={t("filters.sort")}
          data={DECISION_SORTS.map((sort) => ({ value: sort, label: t(`sort.${sort}`) }))}
          value={filters.sort}
          onChange={(value) => { if (value !== null) onChange({ sort: value }); }}
          allowDeselect={false}
          w={170}
          comboboxProps={{ withinPortal: false }}
        />
        <Tooltip label={t(`order.${filters.order}`)}>
          <ActionIcon variant="default" size="lg" aria-label={t(`order.${filters.order}`)} onClick={() => { onChange({ order: filters.order === "asc" ? "desc" : "asc" }); }}>
            {filters.order === "asc" ? <IconArrowUp size={16} /> : <IconArrowDown size={16} />}
          </ActionIcon>
        </Tooltip>
        <Select
          aria-label={t("filters.group")}
          data={GROUPS.filter((group) => showProject || group !== "project").map((group) => ({ value: group, label: t(`group.${group}`) }))}
          value={filters.group}
          onChange={(value) => { if (value !== null) onChange({ group: value }); }}
          allowDeselect={false}
          w={170}
          comboboxProps={{ withinPortal: false }}
        />
        <ViewSwitch
          iconsOnly
          label={t("filters.view")}
          value={filters.view}
          onChange={(view) => { onChange({ view }); }}
          options={VIEWS.map((view) => ({ value: view, label: t(`view.${view}`), icon: VIEW_ICONS[view] }))}
        />
        {changed && (
          <Button variant="subtle" leftSection={<IconX size={14} />} onClick={onClear}>
            {t("filters.clear")}
          </Button>
        )}
      </Group>
    </Stack>
  );
};
