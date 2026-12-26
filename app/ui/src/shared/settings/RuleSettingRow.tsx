import type { RuleSetting } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Badge, Box, Button, Group, Stack, Text } from "@mantine/core";
import { TeammatesLack } from "@shared/catalogs/TeammatesLack";
import { memo } from "react";
import { useTranslation } from "react-i18next";
import { PROFILE_SETTING } from "./fields/ChoiceField";
import { SaveNote } from "./fields/SaveNote";
import { isWide, SettingField } from "./fields/SettingField";
import { ShownValue, useSettingValue } from "./fields/ShownValue";
import { useSaving } from "./fields/use-saving";
import { HISTORY_RULES_SETTING } from "./history-rules";
import { HistoryRules } from "./HistoryRules";
import { useRuleWords } from "./rule-words";
import type { SettingsPlace } from "./rules";
import type { SettingsTree } from "./settings-tree";

/** What stands for a kind of value nothing sets: off, or no words. */
const emptyOf = (value: unknown): unknown => {
  if (typeof value === "boolean") return false;
  return typeof value === "string" ? "" : null;
};

/** Whether a file writes the value that would stand anyway: nothing to mark, and nothing to go back to. */
const standsAnyway = (value: unknown, otherwise: unknown): boolean => {
  if ((value ?? null) === null) return (otherwise ?? null) === null || otherwise === "";
  return JSON.stringify(value) === JSON.stringify(otherwise ?? emptyOf(value));
};

/** The choice that has to be made before a setting counts, in one line. */
const NeedLine = ({ tree, setting }: Readonly<{ tree: SettingsTree; setting: RuleSetting }>) => {
  const need = tree.needOf(setting);
  const above = need === undefined ? undefined : tree.named(need.name);
  return need === undefined || above === undefined ? null : <NeedWords above={above} values={need.values} except={need.except} />;
};

const NeedWords = ({ above, values, except }: Readonly<{ above: RuleSetting; values: readonly unknown[]; except: boolean }>) => {
  const { t, i18n } = useTranslation(NAMESPACES.plans);
  const { words } = useRuleWords();
  const said = useSettingValue(above);
  const value = new Intl.ListFormat(i18n.resolvedLanguage ?? i18n.language, { type: "disjunction" }).format(values.map(said));
  return (
    <Text size="xs" c="dimmed">
      {t(except ? "rules.countsUnless" : "rules.countsWhen", { name: words(above.name, undefined)?.name ?? above.name, value })}
    </Text>
  );
};

interface Props {
  readonly projectId: string;
  /** What the project calls its records folder. */
  readonly records: string | undefined;
  readonly place: SettingsPlace;
  readonly tree: SettingsTree;
  readonly setting: RuleSetting;
  /** Whether the shift has ended, so each value is what was in force. */
  readonly ended: boolean;
}

/** One setting: its name, what it does, whose value it is, its field, and the way back to the value it would otherwise have. One that cannot change shows its value alone. */
export const RuleSettingRow = memo(function RuleSettingRow({ projectId, records, place, tree, setting, ended }: Props) {
  const { t } = useTranslation(NAMESPACES.plans);
  const said = useRuleWords().words(setting.name, records);
  const name = said?.name ?? setting.name;
  const hint = said?.hint ?? setting.description;
  const { save, reset, isSaving, isSaved, refusal } = useSaving(projectId, place, setting.name);
  const own = place.kind !== "project";
  const otherwise = own ? (setting.project ?? setting.builtIn) : setting.builtIn;
  const stands = standsAnyway(setting.value, otherwise);
  const isSetHere = !stands && setting.source === (own ? "own" : "project");
  const canChange = setting.changeable && setting.counts;
  /** The project's history rules are read, edited and reset in full below their own setting. */
  const holdsRules = !own && setting.name === HISTORY_RULES_SETTING;
  const field = canChange ? (
    <Group gap="xs" align="flex-start" wrap={isWide(setting) ? "wrap" : "nowrap"}>
      <Box style={isWide(setting) ? { flex: "1 1 280px", minWidth: 0 } : { minWidth: 0 }}>
        <SettingField projectId={projectId} setting={setting} label={name} disabled={isSaving} refusal={refusal} onSave={save} />
      </Box>
      {isSetHere && !holdsRules && (
        <Button size="compact-xs" variant="subtle" disabled={isSaving} onClick={reset}>
          {t(own ? "rules.useProject" : "rules.useDefault")}
        </Button>
      )}
    </Group>
  ) : (
    setting.counts && (
      <ShownValue projectId={projectId} setting={setting} value={setting.value}>
        {(value) => (
          <Text size="sm" data-testid="setting-value" style={{ overflowWrap: "anywhere" }}>
            {value}
          </Text>
        )}
      </ShownValue>
    )
  );
  return (
    <Stack gap={4} py={6} data-setting data-testid="rule-setting" data-name={setting.name} data-source={setting.source} data-differs={setting.differs}>
      <Group justify="space-between" align="flex-start" wrap="wrap" gap="sm">
        <Stack gap={2} style={{ flex: "1 1 280px", minWidth: 0 }}>
          {/* The name in the rules file stays at hand, for whoever writes it there. */}
          <Text size="sm" fw={500} title={setting.name}>
            {name}
          </Text>
          {hint !== "" && (
            <Text size="xs" c="dimmed">
              {hint}
            </Text>
          )}
          {!setting.counts && <NeedLine tree={tree} setting={setting} />}
          {!ended && !setting.changeable && (
            <Text size="xs" c="dimmed">
              {t("rules.profileDecides")}
            </Text>
          )}
          {setting.adds !== null && (
            <Text size="xs" c="dimmed" data-testid="profile-adds" style={{ overflowWrap: "anywhere" }}>
              {t("rules.profileAdds", { value: setting.adds })}
            </Text>
          )}
          <Group gap={6}>
            {!stands && setting.source !== "built-in" && (
              <Badge size="xs" variant="light" color={setting.source === "own" ? "blue" : "gray"}>
                {t(`rules.source.${place.kind}.${setting.source}`)}
              </Badge>
            )}
            {setting.differs && (
              <Badge size="xs" variant="light" color="orange">
                {t("rules.differs")}
              </Badge>
            )}
            {isSetHere && (
              <ShownValue projectId={projectId} setting={setting} value={otherwise}>
                {(value) => (
                  <Text size="xs" c="dimmed">
                    {t(own ? "rules.projectSays" : "rules.defaultSays", { value })}
                  </Text>
                )}
              </ShownValue>
            )}
          </Group>
        </Stack>
        {!isWide(setting) && field}
      </Group>
      {isWide(setting) && field}
      <SaveNote isSaved={isSaved} refusal={refusal} />
      {!ended && setting.name === PROFILE_SETTING && typeof setting.value === "string" && setting.value !== "" && <TeammatesLack projectId={projectId} profile={setting.value} />}
      {holdsRules && <HistoryRules projectId={projectId} />}
    </Stack>
  );
});
