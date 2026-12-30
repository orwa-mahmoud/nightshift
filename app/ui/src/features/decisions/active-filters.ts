import { NAMESPACES } from "@core/constants";
import { useFormat } from "@shared/format";
import { useActiveLabels } from "@shared/labels/active-labels";
import { keysOf, keysText } from "@shared/labels/use-labels";
import { activeWhen, type ListFilters } from "@shared/table/active-filters";
import type { Choice } from "@shared/ui/choices";
import { useTranslation } from "react-i18next";
import type { FilterOptions } from "./DecisionFilterBar";
import { ALL_STATES, type DecisionFilters, WIDER } from "./filters";

/** What the filters leave in the list of decisions now, each in the words the window of filters gives it. */
export const useActiveDecisionFilters = ({ filters, options, set, clear }: Readonly<{ filters: DecisionFilters; options: FilterOptions; set: (change: Partial<DecisionFilters>) => void; clear: () => void }>): ListFilters => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const picked = (name: "project" | "shift" | "item" | "by", choices: readonly Choice[], gone: (value: string) => string) =>
    activeWhen(filters[name] !== "", () => ({
      id: name,
      name: t(`filters.${name}`),
      value: choices.find((choice) => choice.value === filters[name])?.label ?? gone(filters[name]),
      remove: () => { set(name === "by" ? { by: "" } : WIDER[name]); },
    }));
  const labels = useActiveLabels(options.labels, { priorities: keysOf(filters.priorities), tags: keysOf(filters.tags) }, (wanted) => { set({ priorities: keysText(wanted.priorities), tags: keysText(wanted.tags) }); });
  const day = (name: "parkedFrom" | "parkedTo" | "answeredFrom" | "answeredTo") => activeWhen(filters[name] !== "", () => ({ id: name, name: t(`filters.${name}`), value: format.calendarDate(filters[name]), remove: () => { set({ [name]: "" }); } }));
  // A name is missing while the records are still being read, and gone once they are.
  const nameless = () => (options.isRead ? t("filters.gone") : "…");
  const active = [
    ...activeWhen(filters.state !== ALL_STATES, () => ({ id: "state", name: tCommon("tableTools.state"), value: t(`state.${filters.state}`), remove: () => { set({ state: ALL_STATES }); } })),
    ...picked("project", options.projects, nameless),
    ...picked("shift", options.shifts, (shift) => shift),
    ...picked("item", options.items, nameless),
    ...labels,
    ...day("parkedFrom"),
    ...day("parkedTo"),
    ...activeWhen(filters.decidedBy !== "", () => ({ id: "decidedBy", name: t("filters.decidedBy"), value: filters.decidedBy === "" ? "" : t(`maker.kind.${filters.decidedBy}`), remove: () => { set({ decidedBy: "" }); } })),
    ...picked("by", options.people, (person) => person),
    ...day("answeredFrom"),
    ...day("answeredTo"),
  ];
  return { active, clear: active.length === 0 ? undefined : clear };
};
