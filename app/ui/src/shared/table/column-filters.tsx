import { type TableLink, useFilter, useSearch } from "@adapttable/react/features";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useFormat } from "../format";
import type { ActiveFilter, ListFilters } from "./active-filters";

type Told = (key: string, filter: ActiveFilter | null) => void;

/** Tells how one filter of a table's columns stands, as it changes. It draws nothing. */
const ColumnFilter = <TRow,>({ link, filterKey, onTold }: Readonly<{ link: TableLink<TRow>; filterKey: string; onTold: Told }>) => {
  const format = useFormat();
  const { ready, active, label, value, options, clear } = useFilter(link, filterKey);
  const chosen = Array.isArray(value) ? value : [value];
  const words = format.names(options.filter((option) => chosen.includes(option.value)).map((option) => option.label));
  useEffect(() => {
    onTold(filterKey, ready && active ? { id: filterKey, name: label, value: words, remove: clear } : null);
  }, [onTold, filterKey, ready, active, label, words, clear]);
  return null;
};

/** The filters a table builds from its columns: what narrows it now, and the readers that keep that current, to be drawn once beside the table. */
export const useColumnFilters = <TRow,>(link: TableLink<TRow>, keys: readonly string[]) => {
  const [told, setTold] = useState<ReadonlyMap<string, ActiveFilter>>(new Map());
  const search = useSearch(link);
  const { clear: clearSearch } = search;
  const onTold = useCallback<Told>((key, filter) => {
    setTold((now) => {
      if (filter === null && !now.has(key)) return now;
      const next = new Map(now);
      if (filter === null) next.delete(key);
      else next.set(key, filter);
      return next;
    });
  }, []);
  const filters = useMemo<ListFilters>(() => {
    const active = keys.flatMap((key) => told.get(key) ?? []);
    const clear = () => {
      for (const filter of active) filter.remove?.();
      clearSearch();
    };
    return { active, clear: active.length === 0 ? undefined : clear };
  }, [keys, told, clearSearch]);
  return { filters, isNarrowed: filters.active.length > 0 || search.value.trim() !== "", readers: keys.map((key) => <ColumnFilter key={key} link={link} filterKey={key} onTold={onTold} />) };
};
