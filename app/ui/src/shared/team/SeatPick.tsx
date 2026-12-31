import type { Seat } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Anchor, Select, type SelectProps, Stack, Text } from "@mantine/core";
import { AGENTS_PAGE_PATHS } from "@shared/agents/paths";
import { type ModelChoice, useAgents, useAgentTitle } from "@shared/agents/use-agents";
import { effortsOf, takesEffort } from "@shared/agents/efforts";
import { useClearButton } from "@shared/ui/use-clear-button";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

type FieldProps = Omit<SelectProps, "data" | "searchable" | "nothingFoundMessage" | "inputWrapperOrder" | "allowDeselect" | "clearButtonProps">;

/** What is said about a field stands under it, so fields side by side stay in one line. */
const WRAPPER_ORDER: NonNullable<SelectProps["inputWrapperOrder"]> = ["label", "input", "description", "error"];

/** An agent and its model, by name. Where no agent can be picked it says so, and where to set one up. */
export const SeatSelect = ({ choices, lines = choices, description, disabled = false, ...field }: FieldProps & Readonly<{
  /** The agents and models that can be picked. */
  choices: readonly ModelChoice[];
  /** Every line of the list, when it holds more than those: that nobody works here, or a choice that is saved. */
  lines?: readonly ModelChoice[];
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const { overview, entries } = useAgents();
  const clearButtonProps = useClearButton(field);
  const whyNone = (): ReactNode => {
    if (overview.isError) return tAgents("seat.unread");
    if (overview.isPending || entries.some(({ query }) => query.isPending)) return tAgents("seat.reading");
    return (
      <>
        {tAgents("seat.noAgent")}{" "}
        <Anchor inherit component={Link} to={AGENTS_PAGE_PATHS.all}>
          {tAgents("seat.openAgents")}
        </Anchor>
      </>
    );
  };
  return (
    <Select
      {...field}
      data={[...lines]}
      description={choices.length === 0 ? whyNone() : description}
      inputWrapperOrder={WRAPPER_ORDER}
      nothingFoundMessage={t("agents.noneOffered")}
      disabled={disabled || lines.length === 0}
      clearButtonProps={clearButtonProps}
      allowDeselect={false}
      searchable
    />
  );
};

/** The effort of a seat, from those its model takes; where there is none to pick it says why. */
export const EffortField = ({ seat, disabled = false, placeholder, ...field }: Omit<FieldProps, "value" | "description" | "clearable"> & Readonly<{ seat: Seat | null }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const { agents } = useAgents();
  const titleOf = useAgentTitle();
  const clearButtonProps = useClearButton(field);
  const { efforts, gap } = effortsOf(agents, seat, "shift");
  const saved = seat?.effort;
  const isGone = saved !== undefined && gap === null && agents.some((agent) => agent.host === seat?.host) && !efforts.includes(saved);
  const about = (): string | undefined => {
    if (seat?.model === undefined) return t("agents.fields.effortNeeds");
    return gap === null ? undefined : tAgents(`seat.effort.${gap}`, { agent: titleOf(seat.host) });
  };
  const lines = [...new Set([...efforts, ...(saved === undefined ? [] : [saved])])];
  return (
    <Stack gap={4}>
      <Select {...field} placeholder={placeholder ?? t("council.seat.default")} data={lines} value={saved ?? null} description={about()} inputWrapperOrder={WRAPPER_ORDER} disabled={disabled || seat?.model === undefined || lines.length === 0} allowDeselect={false} clearButtonProps={clearButtonProps} clearable />
      {isGone && (
        <Text size="xs" c="orange" role="status">
          {tAgents("seat.effort.gone", { effort: saved })}
        </Text>
      )}
    </Stack>
  );
};

/** Whether two seats are on one connection of one agent. */
const isSamePlace = (left: Seat, right: Seat): boolean => left.host === right.host && left.connection === right.connection;

/** `to` with the effort of `from`, while it is the same agent and connection and the new model takes it; else the new model's own. */
export const useKeptEffort = (): ((from: Seat | null, to: Seat) => Seat) => {
  const { agents } = useAgents();
  return (from, to) => {
    if (from?.effort === undefined || !isSamePlace(from, to) || to.model === undefined) return to;
    return takesEffort(effortsOf(agents, to, "shift"), from.effort) ? { ...to, effort: from.effort } : to;
  };
};
