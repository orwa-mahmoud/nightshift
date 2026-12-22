import { NAMESPACES } from "@core/constants";
import { type OptionsFilter, Select, Skeleton, Stack, TextInput } from "@mantine/core";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { QueryState } from "../ui/QueryState";
import { usePlans } from "./use-plans";

/** The line of the list that starts a new plan; every plan that waits has a key. */
const NEW_PLAN = "";
const FIELD_HEIGHT = 60;

/** The plans whose name holds what is typed, and always the line that starts a new one: a name nobody has is never taken for a new plan's. */
const withNewPlan: OptionsFilter = ({ options, search }) => {
  const sought = search.trim().toLowerCase();
  return options.filter((option) => "value" in option && (option.value === NEW_PLAN || option.label.toLowerCase().includes(sought)));
};

const spaced = (name: string): string => name.trim().split(/\s+/).join(" ");

/** Whether two names are one plan's, as the core compares them: whatever their case, their spaces and the way their accents were typed. */
const readAlike = (left: string, right: string): boolean => spaced(left).localeCompare(spaced(right), undefined, { sensitivity: "accent" }) === 0;

/**
 * The plan something joins, by its name: one that waits, picked from the list, or a new one, which is
 * a choice of its own with a field for its name. Where no plan waits, only that field is there.
 */
export const PlanPicker = ({ projectId, label, value, onChange, except }: Readonly<{ projectId: string; label: string; value: string; onChange: (value: string) => void; /** The key of a plan that is not offered, such as the one an item leaves. */ except?: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const plans = usePlans(projectId);
  const [naming, setNaming] = useState(false);
  /** The new plan's name as last typed, kept while the person looks at another plan. */
  const [typed, setTyped] = useState("");
  const waiting = (plans.data?.plans ?? []).filter((plan) => plan.key !== except);
  const named = waiting.find((plan) => readAlike(plan.name, value));
  const isFirst = waiting.length === 0;
  const isNew = isFirst || naming || (value !== "" && named === undefined);
  const pick = (key: string | null) => {
    setNaming(key === NEW_PLAN);
    onChange(key === NEW_PLAN ? typed : (waiting.find((plan) => plan.key === key)?.name ?? ""));
  };
  const about = (): string | undefined => {
    if (isFirst) return t("pick.first");
    return named === undefined ? undefined : t("pick.there");
  };
  return (
    <QueryState isPending={plans.isPending} error={plans.error} hasData={plans.data !== undefined} onRetry={() => void plans.refetch()} skeleton={<Skeleton height={FIELD_HEIGHT} radius="md" />}>
      <Stack gap="xs" data-testid="plan-picker">
        {!isFirst && (
          <Select
            label={label}
            placeholder={t("pick.placeholder")}
            data={[...waiting.map((plan) => ({ value: plan.key, label: plan.name })), { value: NEW_PLAN, label: t("new.label") }]}
            value={isNew ? NEW_PLAN : (named?.key ?? null)}
            onChange={pick}
            filter={withNewPlan}
            searchable
            allowDeselect={false}
            dir="auto"
          />
        )}
        {isNew && (
          <TextInput
            label={isFirst ? label : t("pick.name")}
            description={about()}
            inputWrapperOrder={["label", "input", "description"]}
            value={value}
            onChange={(event) => { setTyped(event.currentTarget.value); onChange(event.currentTarget.value); }}
            autoFocus={naming}
            dir="auto"
          />
        )}
      </Stack>
    </QueryState>
  );
};
