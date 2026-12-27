import { useLocalStorage } from "@mantine/hooks";

/** How a shift's lists are drawn. Cards first, so that is the default. */
export const LIST_VIEWS = ["cards", "table"] as const;
export type ListView = (typeof LIST_VIEWS)[number];

/** Where this browser keeps the choice, for the lists of every shift. */
const KEPT = "nightshift.shift.lists";

const isListView = (value: unknown): value is ListView => (LIST_VIEWS as readonly unknown[]).includes(value);

/** Cards or a table for a shift's lists, as the person last chose in this browser. */
export const useListView = (): readonly [ListView, (view: string) => void] => {
  const [kept, keep] = useLocalStorage<ListView>({ key: KEPT, defaultValue: LIST_VIEWS[0], getInitialValueInEffect: false });
  return [isListView(kept) ? kept : LIST_VIEWS[0], (view) => { if (isListView(view)) keep(view); }];
};
