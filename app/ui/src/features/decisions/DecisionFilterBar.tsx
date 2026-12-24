import { FilterPopover, SearchField, ShapeTools, SortMenu } from "@shared/table/TableTools";
import { IN_POPOVER } from "@shared/ui/in-popover";
import { InPageBar } from "@shared/ui/PageActions";
import { DECISION_STATES } from "@contracts/plans";
import type { LabelsResponse } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { LabelFilters } from "@shared/labels/LabelFilters";
import { keysOf, keysText, type Labelled } from "@shared/labels/use-labels";
import { Button, Chip, Group, Input, Select, SimpleGrid, TextInput } from "@mantine/core";
import { type Choice, withSaved } from "@shared/ui/choices";
import { useClearButtons } from "@shared/ui/use-clear-button";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { IconLayoutGrid, IconTable, IconX } from "@tabler/icons-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import styles from "./decisions.module.css";
import { DEFAULT_FILTERS, type DecisionFilters, GROUPS, narrowedBy, SORTS, STATE_CHOICES, type StateChoice, VIEWS } from "./filters";

/** What each narrowing filter can be set to, from the decisions there are. */
export interface FilterOptions {
  readonly projects: readonly Choice[];
  readonly shifts: readonly Choice[];
  readonly items: readonly Choice[];
  readonly people: readonly Choice[];
  /** The labels a decision can carry, and the decisions there are. */
  readonly labels: LabelsResponse;
  readonly records: readonly Labelled[];
}

/** How long the search box waits after the last key before it asks. */
const SEARCH_PAUSE_MS = 250;

const VIEW_ICONS = { cards: <IconLayoutGrid size={16} />, table: <IconTable size={16} /> } as const;

/** The filters about an answer, let go of when only open decisions show. */
const NO_ANSWER = { by: "", answeredFrom: "", answeredTo: "" } as const;

/** Which decisions show by how they stand, one state at a time or every one. */
const StateFilter = ({ value, onChange }: Readonly<{ value: StateChoice; onChange: (state: StateChoice) => void }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  return (
    <Input.Wrapper label={t("filters.state")} labelElement="div">
      <Chip.Group value={value} onChange={onChange}>
        <Group gap={6} role="group" aria-label={t("filters.state")}>
          {STATE_CHOICES.map((state) => (
            <Chip key={state} value={state} size="sm" variant="light">
              {t(`state.${state}`)}
            </Chip>
          ))}
        </Group>
      </Chip.Group>
    </Input.Wrapper>
  );
};

interface Props {
  readonly filters: DecisionFilters;
  readonly onChange: (change: Partial<DecisionFilters>) => void;
  readonly onClear: () => void;
  readonly options: FilterOptions;
  /** Whether the list spans projects, so a project can be chosen and grouped by. */
  readonly showProject: boolean;
}

/**
 * The Decisions page's controls, in the page's bar as on every list: the order and the grouping, the
 * filters with the state first among them, the layout and the search. Every choice goes to the page's address.
 */
export const DecisionFilterBar = ({ filters, onChange, onClear, options, showProject }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const clearButton = useClearButtons();
  const [words, setWords] = useState(filters.words);
  // The box follows the address when that changes under it: Back, a link, or Clear.
  useEffect(() => { setWords(filters.words); }, [filters.words]);
  useEffect(() => {
    if (words === filters.words) return undefined;
    const waiting = setTimeout(() => { onChange({ words }); }, SEARCH_PAUSE_MS);
    return () => { clearTimeout(waiting); };
  }, [words, filters.words, onChange]);
  const changed = (Object.keys(DEFAULT_FILTERS) as (keyof DecisionFilters)[]).some((name) => name !== "view" && filters[name] !== DEFAULT_FILTERS[name]);
  const pick = (name: "shift" | "item" | "by" | "project", choices: readonly Choice[]) => (
    <Select
      label={t(`filters.${name}`)}
      placeholder={t("filters.any")}
      data={withSaved(choices, [filters[name]], name === "project" || name === "item" ? () => t("filters.gone") : undefined)}
      nothingFoundMessage={choices.length === 0 ? t("filters.none") : tCommon("states.noMatch")}
      value={filters[name] === "" ? null : filters[name]}
      onChange={(value) => {
        // A shift belongs to a project and an item to a shift, so a wider choice lets go of the narrower ones.
        onChange({ [name]: value ?? "", ...(name === "project" ? { shift: "", item: "" } : {}), ...(name === "shift" ? { item: "" } : {}) });
      }}
      clearable
      clearButtonProps={clearButton(t(`filters.${name}`))}
      searchable
      comboboxProps={IN_POPOVER}
    />
  );
  const day = (name: "parkedFrom" | "parkedTo" | "answeredFrom" | "answeredTo", from = "") => (
    <TextInput type="date" label={t(`filters.${name}`)} value={filters[name]} error={filters[name] !== "" && filters[name] < from && t("filters.daysReversed")} onChange={(event) => { onChange({ [name]: event.currentTarget.value }); }} />
  );
  return (
    <>
      <InPageBar slot="tools">
        <ShapeTools>
          <SortMenu
            options={SORTS.map((sort) => ({ value: sort, label: t(`sort.${sort}`) }))}
            value={filters.sort}
            direction={filters.order}
            onChange={(sort, order) => { onChange({ sort: SORTS.find((each) => each === sort) ?? DEFAULT_FILTERS.sort, order }); }}
            group={{
              options: GROUPS.filter((group) => showProject || group !== "project").map((group) => ({ value: group, label: t(`group.${group}`) })),
              value: filters.group,
              onChange: (group) => { onChange({ group: GROUPS.find((each) => each === group) ?? DEFAULT_FILTERS.group }); },
            }}
          />
          <FilterPopover active={narrowedBy(filters) > 0 || filters.state !== DEFAULT_FILTERS.state}>
            <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="sm" w={{ base: 260, sm: 460 }}>
              <div className={styles.wide}>
                <StateFilter value={filters.state} onChange={(state) => { onChange({ state, ...(state === DECISION_STATES.open ? NO_ANSWER : {}) }); }} />
              </div>
              {showProject && <div className={styles.wide}>{pick("project", options.projects)}</div>}
              {pick("shift", options.shifts)}
              {pick("item", options.items)}
              <LabelFilters
                labels={options.labels}
                records={options.records}
                filter={{ priorities: keysOf(filters.priorities), tags: keysOf(filters.tags) }}
                onChange={(filter) => { onChange({ priorities: keysText(filter.priorities), tags: keysText(filter.tags) }); }}
              />
              {day("parkedFrom")}
              {day("parkedTo", filters.parkedFrom)}
              {/* An open decision has no answer, so who and when are asked only of the others. */}
              {filters.state !== DECISION_STATES.open && (
                <>
                  <div className={styles.wide}>{pick("by", options.people)}</div>
                  {day("answeredFrom")}
                  {day("answeredTo", filters.answeredFrom)}
                </>
              )}
            </SimpleGrid>
            {/* It stays while there is nothing to clear, so pressing it never drops the focus out of the window of filters. */}
            <Button size="compact-sm" variant="subtle" leftSection={<IconX size={14} />} data-disabled={!changed || undefined} aria-disabled={!changed} onClick={() => { if (changed) onClear(); }}>
              {t("filters.clear")}
            </Button>
          </FilterPopover>
        </ShapeTools>
        <ViewSwitch
          inBar
          iconsOnly
          label={t("filters.view")}
          value={filters.view}
          onChange={(view) => { onChange({ view }); }}
          options={VIEWS.map((view) => ({ value: view, label: t(`view.${view}`), icon: VIEW_ICONS[view] }))}
        />
      </InPageBar>
      <InPageBar slot="search">
        <SearchField label={tCommon("tableTools.search")} value={words} onChange={setWords} standing />
      </InPageBar>
    </>
  );
};
