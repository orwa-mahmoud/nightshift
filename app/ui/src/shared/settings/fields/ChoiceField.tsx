import { PROFILES_CATALOG } from "@contracts/catalogs";
import type { HeldProfile } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Select } from "@mantine/core";
import { useCatalogs } from "@shared/catalogs/api";
import { withSaved } from "@shared/ui/choices";
import { createContext, useContext } from "react";
import { useTranslation } from "react-i18next";
import { useRuleWords } from "../rule-words";
import { type FieldProps, textIn } from "./field";

const FIELD_WIDTH = 260;

/** The setting that says which profile a project, a plan or a shift takes. */
export const PROFILE_SETTING = "plan.profile";

/** The copy of a profile the plan or the shift on show holds, which keeps its title when the profile is gone. */
export const HeldProfileCopy = createContext<HeldProfile | null>(null);

/** What the project's profiles are called, by their keys; one that is gone goes by the title of the copy held, else by its key. */
export const useProfileName = (projectId: string): ((key: string) => string) => {
  const profiles = useCatalogs(projectId).data?.catalogs.find((catalog) => catalog.name === PROFILES_CATALOG)?.entries;
  const held = useContext(HeldProfileCopy);
  return (key) => profiles?.find((profile) => profile.key === key)?.title ?? (held?.key === key ? held.title : key);
};

type ChoiceProps = Omit<FieldProps, "projectId" | "refusal">;

const OneOf = ({ setting, label, disabled, onSave, nameOf, none }: ChoiceProps & Readonly<{ nameOf: (value: string) => string; none: string }>) => (
  <Select
    aria-label={label}
    size="xs"
    w={FIELD_WIDTH}
    data={withSaved(setting.choices.map((value) => ({ value, label: nameOf(value) })), [textIn(setting.value)], nameOf)}
    value={typeof setting.value === "string" ? setting.value : null}
    placeholder={none}
    onChange={(value) => { if (value !== null) onSave(value); }}
    allowDeselect={false}
    disabled={disabled}
  />
);

/** One of the words a setting takes. */
export const ChoiceField = (props: ChoiceProps) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { choice } = useRuleWords();
  return <OneOf {...props} nameOf={(value) => (value === "" ? t("rules.empty") : choice(value, props.setting.name))} none={t("rules.none")} />;
};

/** One of the project's profiles, by its title. */
export const ProfileField = ({ projectId, ...props }: Omit<FieldProps, "refusal">) => {
  const nameOf = useProfileName(projectId);
  const { emptyOf } = useRuleWords();
  return <OneOf {...props} nameOf={nameOf} none={emptyOf(props.setting)} />;
};
