import { type CatalogEntry, PROFILE_CHECKS, PROFILE_KEPT, PROFILE_PERMISSIONS, PROFILES_CATALOG } from "@contracts/catalogs";
import type { Plan, ShiftChecks, StartOptions } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Select, Stack, Text } from "@mantine/core";
import { useCatalogs } from "@shared/catalogs/api";
import { useFactWords } from "@shared/catalogs/words";
import { useFormat } from "@shared/format";
import { cadenceOf } from "@shared/profiles/cadence";
import { PartsRead } from "@shared/profiles/ProfileParts";
import { useRuleSettings } from "@shared/settings/rules";
import { useTranslation } from "react-i18next";

/** The answer that starts the plan with no profile of its own. */
export const NO_PROFILE = "";

/** The setting each part of a profile decides, where it decides one. */
const SETTING_OF: Readonly<Record<string, string>> = {
  [PROFILE_CHECKS]: "shift.verificationProfile",
  ...Object.fromEntries(PROFILE_KEPT.map((kept) => [kept, kept])),
  ...Object.fromEntries(PROFILE_PERMISSIONS.map((category) => [category, `elevation.${category}.policy`])),
};

/** An entry of the profiles by its key, once the catalogs are read. */
const useProfileEntry = (projectId: string, key: string | null): CatalogEntry | undefined =>
  useCatalogs(projectId).data?.catalogs.find(({ name }) => name === PROFILES_CATALOG)?.entries.find((entry) => entry.key === key);

/** When the checks run once the plan starts with that profile; null where it does not say, or the plan says it itself. */
export const useProfileChecks = (projectId: string, plan: Plan, key: string | null): ShiftChecks | null => {
  const said = useProfileEntry(projectId, key)?.facts.find(({ name }) => name === PROFILE_CHECKS)?.value;
  return said === undefined || plan.shift?.checks.source === "plan" ? null : cadenceOf(said);
};

/** The parts of the profile that the plan has a value of its own for, which stands. */
const useStandingParts = (projectId: string, planKey: string, entry: CatalogEntry | undefined): readonly string[] => {
  const settings = useRuleSettings(projectId, { kind: "plan", planKey }).data?.settings;
  return (entry?.facts ?? []).flatMap(({ name }) => (settings?.some((setting) => setting.name === SETTING_OF[name] && setting.source === "own") === true ? [name] : []));
};

/** Which profile a plan without one starts with. The start waits for the answer, "no profile" being one, and the parts of the one chosen are shown at once. */
export const StartProfile = ({ projectId, planKey, options, value, onChange }: Readonly<{
  projectId: string;
  planKey: string;
  options: StartOptions;
  /** The profile's key, `NO_PROFILE`, or null while the person has not said. */
  value: string | null;
  onChange: (value: string) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const words = useFactWords();
  const format = useFormat();
  const catalogs = useCatalogs(projectId).data?.catalogs ?? [];
  const entry = useProfileEntry(projectId, value);
  const stands = useStandingParts(projectId, planKey, entry);
  return (
    <Stack gap="xs" data-testid="start-profile">
      <Select
        label={t("start.profile.label")}
        description={t("start.profile.ask")}
        placeholder={t("start.profile.choose")}
        data={[{ value: NO_PROFILE, label: t("start.profile.none") }, ...options.profiles.map(({ key, title }) => ({ value: key, label: title }))]}
        value={value}
        onChange={(picked) => { if (picked !== null) onChange(picked); }}
        allowDeselect={false}
        required
      />
      {value === NO_PROFILE && <Text size="sm" c="dimmed">{t("start.profile.noneSays")}</Text>}
      {entry !== undefined && <PartsRead entry={entry} catalogs={catalogs} />}
      {stands.length > 0 && <Text size="sm" c="dimmed" data-testid="profile-stands">{t("start.profile.stands", { parts: format.names(stands.map((part) => words.name(part))) })}</Text>}
    </Stack>
  );
};
