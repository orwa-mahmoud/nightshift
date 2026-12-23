import { NAMESPACES } from "@core/constants";
import { Button, Group, Select, TextInput } from "@mantine/core";
import { useClearButtons } from "@shared/ui/use-clear-button";
import { IconCalendar, IconFolder, IconSparkles, IconUser } from "@tabler/icons-react";
import { useSearchParams } from "react-router";
import { useTranslation } from "react-i18next";
import { dayValue, defaultRange, PERIODS, type ModelChoice, type Period } from "./usage-filter";

/** Where the History page keeps its filter in the address, so a reload or a shared link keeps it. */
const PARAMS = { period: "period", from: "from", to: "to", model: "model", project: "project", teammate: "teammate" } as const;

export interface UsageFilterState {
  readonly period: Period;
  readonly from: string | null;
  readonly to: string | null;
  /** The model's name as a person picks it, such as Opus 5.5. */
  readonly model: string | null;
  /** The project's id. */
  readonly project: string | null;
  readonly teammate: string | null;
}

const PERIOD_NAMES: readonly string[] = Object.values(PERIODS);

const isPeriod = (value: string | null): value is Period => value !== null && PERIOD_NAMES.includes(value);

/** The History filter as the address holds it, and the ways to change it. Defaults leave the address clean. */
export const useUsageFilterState = () => {
  const [params, setParams] = useSearchParams();
  const asked = params.get(PARAMS.period);
  const state: UsageFilterState = {
    period: isPeriod(asked) ? asked : PERIODS.all,
    from: params.get(PARAMS.from),
    to: params.get(PARAMS.to),
    model: params.get(PARAMS.model),
    project: params.get(PARAMS.project),
    teammate: params.get(PARAMS.teammate),
  };
  const update = (changes: Partial<Record<keyof typeof PARAMS, string | null>>) => {
    setParams(
      (current) => {
        const next = new URLSearchParams(current);
        for (const [key, value] of Object.entries(changes)) {
          const param = PARAMS[key as keyof typeof PARAMS];
          if (value === null || (key === "period" && value === PERIODS.all)) next.delete(param);
          else next.set(param, value);
        }
        return next;
      },
      { replace: true },
    );
  };
  const choosePeriod = (period: Period) => {
    if (period !== PERIODS.custom) {
      update({ period, from: null, to: null });
      return;
    }
    const range = defaultRange(new Date());
    update({ period, from: state.from ?? range.from, to: state.to ?? range.to });
  };
  return {
    state,
    choosePeriod,
    setFrom: (from: string) => { update({ from: from === "" ? null : from }); },
    setTo: (to: string) => { update({ to: to === "" ? null : to }); },
    setModel: (model: string | null) => { update({ model }); },
    setProject: (project: string | null) => { update({ project }); },
    setTeammate: (teammate: string | null) => { update({ teammate }); },
    clear: () => { update({ period: null, from: null, to: null, model: null, project: null, teammate: null }); },
  };
};

interface Props {
  readonly filter: ReturnType<typeof useUsageFilterState>;
  readonly choices: readonly ModelChoice[];
  readonly projects: readonly { readonly projectId: string; readonly name: string }[];
  /** The people to pick from; none while only one is known. */
  readonly teammates: readonly string[];
  /** The custom range runs backwards, so it counts nothing until it is fixed. */
  readonly reversed: boolean;
}

/** The period, project, teammate and model the History page counts, set from the page bar. */
export const UsageFilters = ({ filter, choices, projects, teammates, reversed }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const clearButton = useClearButtons();
  const { state } = filter;
  const today = dayValue(new Date());
  const chosen = choices.some((choice) => choice.name === state.model) ? state.model : null;
  const narrowed = state.period !== PERIODS.all || state.model !== null || state.project !== null || state.teammate !== null;
  return (
    <Group gap="xs" wrap="nowrap">
      <Select
        size="sm"
        w={176}
        radius="xl"
        aria-label={t("filters.period")}
        leftSection={<IconCalendar size={16} />}
        value={state.period}
        allowDeselect={false}
        onChange={(value) => { if (isPeriod(value)) filter.choosePeriod(value); }}
        data={Object.values(PERIODS).map((value) => ({ value, label: t(`filters.periods.${value}`) }))}
      />
      {state.period === PERIODS.custom && (
        <>
          <TextInput
            type="date"
            size="sm"
            radius="xl"
            w={156}
            aria-label={t("filters.from")}
            value={state.from ?? ""}
            max={state.to ?? today}
            error={reversed}
            onChange={(event) => { filter.setFrom(event.currentTarget.value); }}
          />
          <TextInput
            type="date"
            size="sm"
            radius="xl"
            w={156}
            aria-label={t("filters.to")}
            value={state.to ?? ""}
            min={state.from ?? undefined}
            max={today}
            error={reversed}
            onChange={(event) => { filter.setTo(event.currentTarget.value); }}
          />
        </>
      )}
      <Select
        size="sm"
        w={176}
        radius="xl"
        aria-label={t("filters.project")}
        leftSection={<IconFolder size={16} />}
        placeholder={t("filters.allProjects")}
        value={projects.some((project) => project.projectId === state.project) ? state.project : null}
        clearable
        clearButtonProps={clearButton(t("filters.project"))}
        searchable
        nothingFoundMessage={t("filters.noProject")}
        onChange={filter.setProject}
        data={projects.map((project) => ({ value: project.projectId, label: project.name }))}
      />
      {teammates.length > 0 && (
        <Select
          size="sm"
          w={176}
          radius="xl"
          aria-label={t("filters.teammate")}
          leftSection={<IconUser size={16} />}
          placeholder={t("filters.allTeammates")}
          value={state.teammate !== null && teammates.includes(state.teammate) ? state.teammate : null}
          clearable
          clearButtonProps={clearButton(t("filters.teammate"))}
          searchable
          nothingFoundMessage={t("filters.noTeammate")}
          onChange={filter.setTeammate}
          data={[...teammates]}
        />
      )}
      <Select
        size="sm"
        w={188}
        radius="xl"
        aria-label={t("filters.model")}
        leftSection={<IconSparkles size={16} />}
        placeholder={t("filters.allModels")}
        value={chosen}
        clearable
        clearButtonProps={clearButton(t("filters.model"))}
        searchable
        nothingFoundMessage={t("filters.noModel")}
        onChange={filter.setModel}
        data={choices.map((choice) => choice.name)}
      />
      {/* Hidden rather than gone while nothing is narrowed, so the filters beside it never move under the pointer. */}
      <Button variant="subtle" size="sm" radius="xl" onClick={filter.clear} style={{ visibility: narrowed ? "visible" : "hidden" }}>
        {t("filters.clear")}
      </Button>
    </Group>
  );
};
