import type { RuleSetting } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, Stack, Text } from "@mantine/core";
import { TeammatesLack } from "@shared/catalogs/TeammatesLack";
import { useFormat } from "@shared/format";
import { memo } from "react";
import { useTranslation } from "react-i18next";
import { PROFILE_SETTING, useProfileName } from "./fields/ChoiceField";
import { SaveNote } from "./fields/SaveNote";
import { isMessage, isWide, SettingField } from "./fields/SettingField";
import { ShownValue, useSettingValue } from "./fields/ShownValue";
import { useSaving } from "./fields/use-saving";
import { HISTORY_RULES_SETTING } from "./history-rules";
import { HistoryRules } from "./HistoryRules";
import { useRuleWords } from "./rule-words";
import type { SettingsPlace } from "./rules";
import { isSetAt, otherwiseOf, type SettingsTree, standsAnyway } from "./settings-tree";
import classes from "./settings.module.css";

/** The choice that has to be made before a setting counts, in one line. */
const NeedLine = ({ tree, setting }: Readonly<{ tree: SettingsTree; setting: RuleSetting }>) => {
  const need = tree.needOf(setting);
  const above = need === undefined ? undefined : tree.named(need.name);
  return need === undefined || above === undefined ? null : <NeedWords above={above} values={need.values} except={need.except} />;
};

const NeedWords = ({ above, values, except }: Readonly<{ above: RuleSetting; values: readonly unknown[]; except: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const { words } = useRuleWords();
  const said = useSettingValue(above);
  const value = format.either(values.map(said));
  return (
    <Text size="xs" c="dimmed">
      {t(except ? "rules.countsUnless" : "rules.countsWhen", { name: words(above.name, undefined)?.name ?? above.name, value })}
    </Text>
  );
};

/** Whose value a setting has, in a word or two; the profile by its name. */
const SourceBadge = ({ projectId, place, setting }: Readonly<{ projectId: string; place: SettingsPlace; setting: RuleSetting }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const nameOf = useProfileName(projectId);
  return (
    <Badge size="xs" variant="light" color={setting.source === "own" ? "blue" : "gray"}>
      {setting.source === "profile" && setting.from !== null ? t("rules.fromProfile", { profile: nameOf(setting.from) }) : t(`rules.source.${place.kind}.${setting.source}`)}
    </Badge>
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
  const otherwise = otherwiseOf(setting, place.kind);
  const stands = standsAnyway(setting.value, otherwise);
  const isSetHere = isSetAt(setting, place.kind);
  const canChange = setting.changeable && setting.counts;
  /** The project's history rules are read, edited and reset in full below their own setting. */
  const holdsRules = !own && setting.name === HISTORY_RULES_SETTING;
  /** Whether the value stands under the words, over the whole line. */
  const isUnder = canChange ? isWide(setting) : isMessage(setting);
  const value = (
    <Stack gap={4} className={isUnder ? classes.wide : undefined}>
      {canChange && <SettingField projectId={projectId} setting={setting} label={name} disabled={isSaving} refusal={refusal} onSave={save} />}
      {!canChange && setting.counts && (
        <ShownValue projectId={projectId} setting={setting} value={setting.value}>
          {(said) => (
            <Text size="sm" fw={isUnder ? undefined : 500} dir="auto" data-testid="setting-value" className={isUnder ? classes.message : classes.value}>
              {said}
            </Text>
          )}
        </ShownValue>
      )}
      {isSetHere && (
        <ShownValue projectId={projectId} setting={setting} value={otherwise}>
          {(said) => (
            <Text size="xs" c="dimmed" className={classes.value} lineClamp={3}>
              {t(own ? "rules.projectSays" : "rules.defaultSays", { value: said })}
            </Text>
          )}
        </ShownValue>
      )}
      {canChange && isSetHere && !holdsRules && (
        <Button size="compact-xs" variant="subtle" style={{ alignSelf: "flex-start" }} disabled={isSaving} onClick={reset}>
          {t(own ? "rules.useProject" : "rules.useDefault")}
        </Button>
      )}
      <SaveNote isSaved={isSaved} refusal={refusal} />
    </Stack>
  );
  return (
    <Stack gap="xs" data-setting data-testid="rule-setting" data-name={setting.name} data-source={setting.source} data-differs={setting.differs}>
      <div className={classes.row}>
        <Stack gap={2}>
          <Text size="sm" fw={500}>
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
            {(!stands || setting.source === "profile") && setting.source !== "built-in" && <SourceBadge projectId={projectId} place={place} setting={setting} />}
            {setting.differs && (
              <Badge size="xs" variant="light" color="orange">
                {t("rules.differs")}
              </Badge>
            )}
          </Group>
        </Stack>
        {value}
      </div>
      {!ended && setting.name === PROFILE_SETTING && typeof setting.value === "string" && setting.value !== "" && <TeammatesLack projectId={projectId} profile={setting.value} />}
      {holdsRules && <HistoryRules projectId={projectId} />}
    </Stack>
  );
});
