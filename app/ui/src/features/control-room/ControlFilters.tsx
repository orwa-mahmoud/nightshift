import { NAMESPACES } from "@core/constants";
import { Select } from "@mantine/core";
import { useAddressParams } from "@shared/hooks/use-address-params";
import { projectChoices, useProjectNames } from "@shared/project-names";
import { useProjects } from "@shared/projects/use-projects";
import { activeWhen, type ListFilters } from "@shared/table/active-filters";
import { ActiveFilters } from "@shared/table/ActiveFilters";
import { FilterPopover, ShapeTools } from "@shared/table/TableTools";
import { IN_POPOVER } from "@shared/ui/in-popover";
import { InPageBar } from "@shared/ui/PageActions";
import { useClearButtons } from "@shared/ui/use-clear-button";
import { useTranslation } from "react-i18next";
import { type Scope, SCOPES } from "./groups";

/** Where the page keeps what it is narrowed to, so a reload or a shared link keeps it. */
const PARAM = "of";

/** What the page is narrowed to, as the address holds it, and the way to change it. */
export const useScope = (): readonly [Scope, (scope: Scope | null) => void] => {
  const [params, setParams] = useAddressParams();
  const change = (scope: Scope | null) => {
    setParams(
      (current) => {
        const next = new URLSearchParams(current);
        if (scope === null || scope === SCOPES.all) next.delete(PARAM);
        else next.set(PARAM, scope);
        return next;
      },
      { replace: true },
    );
  };
  return [params.get(PARAM) ?? SCOPES.all, change] as const;
};

/** Narrows the page to one project or to Nightshift's work, from the filter button of the page bar. */
export const ControlFilters = ({ scope, onChange }: Readonly<{ scope: Scope; onChange: (scope: Scope | null) => void }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const clearButton = useClearButtons();
  const { data } = useProjects();
  const names = useProjectNames();
  const choices = [{ value: SCOPES.nightshift, label: t("filter.nightshift") }, ...projectChoices(data?.projects ?? [], names)];
  const clear = () => { onChange(null); };
  const active = activeWhen(scope !== SCOPES.all, () => ({ id: "scope", name: t("filter.show"), value: choices.find(({ value }) => value === scope)?.label ?? t("filter.unknown"), remove: clear }));
  const filters: ListFilters = { active, clear: active.length === 0 ? undefined : clear };
  return (
    <>
      <InPageBar slot="tools">
        <ShapeTools>
          <FilterPopover filters={filters}>
            <Select
              w={260}
              label={t("filter.show")}
              placeholder={t("filter.all")}
              value={scope === SCOPES.all ? null : scope}
              clearable
              clearButtonProps={clearButton(t("filter.show"))}
              searchable
              nothingFoundMessage={t("filter.none")}
              onChange={onChange}
              data={choices}
              comboboxProps={IN_POPOVER}
            />
          </FilterPopover>
        </ShapeTools>
      </InPageBar>
      <ActiveFilters filters={filters} />
    </>
  );
};
