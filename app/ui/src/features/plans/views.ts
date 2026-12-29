import { useViewParam } from "@shared/hooks/use-view-param";

/** The parts of a plan's page: its items with who works them and how they are checked, its contract, its settings, and planning it together. */
export const VIEWS = { items: "items", contract: "contract", settings: "settings", council: "council" } as const;
export type View = (typeof VIEWS)[keyof typeof VIEWS];

/** Those a person goes between; planning together opens from the bar above. */
export const TABS = [VIEWS.items, VIEWS.contract, VIEWS.settings] as const;

/** The part of the plan's page that is shown, and the way to another one. */
export const usePlanView = () => useViewParam<View>("part", Object.values(VIEWS));
