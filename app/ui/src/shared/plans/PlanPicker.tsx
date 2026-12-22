import { NAMESPACES } from "@core/constants";
import { Autocomplete } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { QueryState } from "../ui/QueryState";
import { usePlans } from "./use-plans";

/** A field for the plan something joins: one that waits, or the name of a new one, which it says it starts. */
export const PlanPicker = ({ projectId, label, value, onChange }: Readonly<{ projectId: string; label: string; value: string; onChange: (value: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const plans = usePlans(projectId);
  const names = (plans.data?.plans ?? []).map((plan) => plan.name);
  const name = value.trim();
  return (
    <QueryState isPending={plans.isPending} error={plans.error} hasData={plans.data !== undefined} onRetry={() => void plans.refetch()}>
      <Autocomplete
        label={label}
        placeholder={t("pick.placeholder")}
        description={name !== "" && !names.includes(name) ? t("pick.starts", { name }) : undefined}
        inputWrapperOrder={["label", "input", "description"]}
        data={names}
        value={value}
        onChange={onChange}
        dir="auto"
      />
    </QueryState>
  );
};
