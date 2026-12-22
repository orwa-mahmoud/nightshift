import type { RuleSetting } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Accordion, Badge, Button, Checkbox, Group, NumberInput, Select, Stack, Switch, Text, Textarea, TextInput } from "@mantine/core";
import { useFailureText } from "@shared/api/failure";
import { useRecordsName } from "@shared/projects/use-projects";
import { QueryState } from "@shared/ui/QueryState";
import { memo, useDeferredValue, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { HISTORY_RULES_SETTING } from "./history-rules";
import { HistoryRules } from "./HistoryRules";
import { groupOf, RULE_GROUPS, useRuleWords } from "./rule-words";
import { type SettingsPlace, useRuleSettings, useSetRuleSetting } from "./rules";

const JSON_INDENT = 2;

/** A value as the screen writes it. */
const useShown = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { choice } = useRuleWords();
  return (value: unknown, choices: readonly string[] = []): string => {
    if (value === null || value === undefined) return t("rules.none");
    if (value === "") return t("rules.empty");
    if (typeof value === "boolean") return t(value ? "rules.on" : "rules.off");
    if (typeof value !== "string") return JSON.stringify(value);
    return choices.includes(value) ? choice(value) : value;
  };
};

type Save = (value: unknown) => void;

/** What a field for words or a number holds to begin with. */
const typedOf = (value: unknown): string => (typeof value === "string" || typeof value === "number" ? String(value) : "");

/** Words or a number, saved when the person leaves the field or presses Enter. */
const Typed = ({ setting, label, disabled, onSave }: Readonly<{ setting: RuleSetting; label: string; disabled: boolean; onSave: Save }>) => {
  const start = typedOf(setting.value);
  const [typed, setTyped] = useState<string>(start);
  useEffect(() => { setTyped(start); }, [start]);
  const save = () => {
    if (typed === start) return;
    if (setting.kind !== "number") { onSave(typed); return; }
    if (typed.trim() === "") {
      if (setting.nullable) onSave(null);
      else setTyped(start);
      return;
    }
    const n = Number(typed);
    if (Number.isInteger(n) && (setting.minimum === null || n >= setting.minimum)) onSave(n);
    else setTyped(start);
  };
  const keys = (event: React.KeyboardEvent) => { if (event.key === "Enter") { event.preventDefault(); save(); } };
  const least = setting.minimum === null ? {} : { min: setting.minimum };
  return setting.kind === "number" ? (
    <NumberInput aria-label={label} size="xs" w={140} {...least} allowDecimal={false} value={typed} onChange={(v) => { setTyped(String(v)); }} onBlur={save} onKeyDown={keys} disabled={disabled} />
  ) : (
    <TextInput aria-label={label} size="xs" w={260} value={typed} onChange={(event) => { setTyped(event.currentTarget.value); }} onBlur={save} onKeyDown={keys} disabled={disabled} />
  );
};

/** A list or a block, written as JSON and saved with its button. */
const JsonField = ({ setting, label, disabled, onSave }: Readonly<{ setting: RuleSetting; label: string; disabled: boolean; onSave: Save }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const start = (setting.value ?? null) === null ? "" : JSON.stringify(setting.value, null, JSON_INDENT);
  const [typed, setTyped] = useState(start);
  const [wrong, setWrong] = useState(false);
  useEffect(() => { setTyped(start); setWrong(false); }, [start]);
  const save = () => {
    try {
      onSave(JSON.parse(typed) as unknown);
      setWrong(false);
    } catch {
      setWrong(true);
    }
  };
  return (
    <Stack gap={4} w={320}>
      <Textarea aria-label={label} size="xs" autosize minRows={2} maxRows={10} ff="monospace" value={typed} onChange={(event) => { setTyped(event.currentTarget.value); }} error={wrong ? t("rules.notJson") : undefined} disabled={disabled} />
      <Button size="compact-xs" variant="light" style={{ alignSelf: "flex-end" }} disabled={disabled || typed === start} onClick={save}>
        {t("rules.save")}
      </Button>
    </Stack>
  );
};

/** The control a setting's kind takes. */
const Control = ({ setting, label, disabled, onSave }: Readonly<{ setting: RuleSetting; label: string; disabled: boolean; onSave: Save }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { choice: choiceName } = useRuleWords();
  switch (setting.kind) {
    case "switch":
      return <Switch aria-label={label} checked={setting.value === true} disabled={disabled} onChange={(event) => { onSave(event.currentTarget.checked); }} />;
    case "choice":
      return (
        <Select
          aria-label={label}
          size="xs"
          w={220}
          data={setting.choices.map((choice) => ({ value: choice, label: choice === "" ? t("rules.empty") : choiceName(choice) }))}
          value={typeof setting.value === "string" ? setting.value : null}
          onChange={(value) => { if (value !== null) onSave(value); }}
          allowDeselect={false}
          disabled={disabled}
        />
      );
    case "json":
      return <JsonField setting={setting} label={label} disabled={disabled} onSave={onSave} />;
    default:
      return <Typed setting={setting} label={label} disabled={disabled} onSave={onSave} />;
  }
};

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

interface RowProps {
  readonly projectId: string;
  /** What the project calls its records folder. */
  readonly records: string | undefined;
  readonly place: SettingsPlace;
  readonly setting: RuleSetting;
}

/** One setting: its name, what it does, whose value it is, its control, and the way back to the value it would otherwise have. */
const Row = memo(function Row({ projectId, records, place, setting }: RowProps) {
  const { t } = useTranslation(NAMESPACES.plans);
  const shown = useShown();
  const said = useRuleWords().words(setting.name, records);
  const name = said?.name ?? setting.name;
  const hint = said?.hint ?? setting.description;
  const failure = useFailureText();
  const change = useSetRuleSetting(projectId, place);
  const own = place.kind !== "project";
  const otherwise = own ? (setting.project ?? setting.builtIn) : setting.builtIn;
  const stands = standsAnyway(setting.value, otherwise);
  const canReset = !stands && setting.source === (own ? "own" : "project");
  const disabled = change.isPending || !setting.changeable;
  /** The project's history rules are read, edited and reset in full below their own setting. */
  const holdsRules = !own && setting.name === HISTORY_RULES_SETTING;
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
          <Group gap={6}>
            {!stands && setting.source !== "built-in" && (
              <Badge size="xs" variant="light" color={setting.source === "own" ? "blue" : "gray"}>
                {t(`rules.source.${own ? place.kind : "project"}.${setting.source}`)}
              </Badge>
            )}
            {setting.differs && (
              <Badge size="xs" variant="light" color="orange">
                {t("rules.differs")}
              </Badge>
            )}
            {canReset && (
              <Text size="xs" c="dimmed">
                {t(own ? "rules.projectSays" : "rules.defaultSays", { value: shown(otherwise, setting.choices) })}
              </Text>
            )}
          </Group>
          {!setting.changeable && (
            <Text size="xs" c="dimmed">
              {t("rules.deadlineElsewhere")}
            </Text>
          )}
        </Stack>
        <Group gap="xs" align="flex-start" wrap="nowrap">
          <Control setting={setting} label={name} disabled={disabled} onSave={(value) => { change.mutate({ name: setting.name, value }); }} />
          {canReset && setting.changeable && !holdsRules && (
            <Button size="compact-xs" variant="subtle" disabled={change.isPending} onClick={() => { change.mutate({ name: setting.name, reset: true }); }}>
              {t(own ? "rules.useProject" : "rules.useDefault")}
            </Button>
          )}
        </Group>
      </Group>
      {change.error !== null && (
        <Text size="xs" c="red" role="alert">
          {failure(change.error)}
        </Text>
      )}
      {holdsRules && <HistoryRules projectId={projectId} />}
    </Stack>
  );
});

/** The names a catalog's folders and template had before the catalogs block: shown only where a rules file still uses one. */
const OLDER_NAMES = ["edgeCases.", "gates.", "receipts.evidence.kind"] as const;
const isOlderName = (name: string): boolean => OLDER_NAMES.some((older) => name.startsWith(older));

interface RuleGroupsProps {
  readonly projectId: string;
  /** What the project calls its records folder. */
  readonly records: string | undefined;
  readonly place: SettingsPlace;
  readonly settings: readonly RuleSetting[];
  /** The words to look for; empty finds them all. */
  readonly search: string;
  readonly onlyDiffering: boolean;
}

/** The settings a search finds, in their groups. The groups stand open while it looks for some of them. */
const RuleGroups = memo(function RuleGroups({ projectId, records, place, settings, search, onlyDiffering }: RuleGroupsProps) {
  const { t } = useTranslation(NAMESPACES.plans);
  const [open, setOpen] = useState<string[]>([]);
  const words = search.trim().toLowerCase();
  const { words: wordsOf } = useRuleWords();
  const said = (setting: RuleSetting): string => {
    const own = wordsOf(setting.name, records);
    return [setting.name, own?.name, own?.hint ?? setting.description].join(" ").toLowerCase();
  };
  const shownSettings = settings.filter((setting) => (!onlyDiffering || setting.differs) && (words === "" || said(setting).includes(words)) && !(isOlderName(setting.name) && setting.source === "built-in"));
  const groups = RULE_GROUPS.filter((group) => shownSettings.some((setting) => groupOf(setting.name) === group));
  const filtering = words !== "" || onlyDiffering;
  if (shownSettings.length === 0) {
    return (
      <Text size="sm" c="dimmed">
        {t(onlyDiffering && words === "" ? "rules.noneDiffer" : "rules.noMatch")}
      </Text>
    );
  }
  return (
    // Without an animation, a search that opens every group lays the page out once.
    <Accordion multiple variant="separated" transitionDuration={0} keepMounted keepMountedMode="display-none" value={filtering ? [...groups] : open} onChange={setOpen}>
      {groups.map((group) => {
        const inGroup = shownSettings.filter((setting) => groupOf(setting.name) === group);
        const changed = inGroup.filter((setting) => setting.differs).length;
        return (
          <Accordion.Item key={group} value={group}>
            <Accordion.Control>
              <Group gap="xs">
                <Text size="sm" fw={600}>
                  {t(`rules.groups.${group}`)}
                </Text>
                <Text size="xs" c="dimmed">
                  {t("rules.count", { number: inGroup.length })}
                </Text>
                {changed > 0 && (
                  <Badge size="xs" variant="light" color="orange">
                    {t("rules.differingCount", { number: changed })}
                  </Badge>
                )}
              </Group>
            </Accordion.Control>
            <Accordion.Panel>
              <Stack gap={0}>
                {inGroup.map((setting) => (
                  <Row key={setting.name} projectId={projectId} records={records} place={place} setting={setting} />
                ))}
              </Stack>
            </Accordion.Panel>
          </Accordion.Item>
        );
      })}
    </Accordion>
  );
});

/**
 * Every setting of the rules file at one place: the project's own, or a waiting plan's or a shift's,
 * which start from the project's and hold a change for themselves alone. Each shows its value, whose
 * it is and a way back; a plan or a shift also shows which differ from the project. A screen that
 * has a search of its own passes its words as `search`, and no second field is drawn. A letter shows
 * as it is typed, and the settings follow once the computer has time for them. `opensAt` names a
 * setting a link leads to: the search starts with it, and clearing the search shows the rest.
 */
export const RuleSettings = ({ projectId, place, search, opensAt = null }: Readonly<{ projectId: string; place: SettingsPlace; search?: string; opensAt?: string | null }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { words } = useRuleWords();
  const settings = useRuleSettings(projectId, place);
  const records = useRecordsName(projectId);
  const [typed, setTyped] = useState(() => (opensAt === null ? "" : (words(opensAt)?.name ?? opensAt)));
  const found = useDeferredValue(typed);
  const [onlyDiffering, setOnlyDiffering] = useState(false);
  const all = settings.data?.settings;
  return (
    <QueryState isPending={settings.isPending} error={settings.error} hasData={all !== undefined} onRetry={() => void settings.refetch()}>
      {all !== undefined && (
        <Stack gap="sm" data-testid="rule-settings" data-place={place.kind}>
          <Text size="sm" c="dimmed">
            {t(`rules.intro.${place.kind}`)}
          </Text>
          {(search === undefined || place.kind !== "project") && (
            <Group gap="md" align="center" wrap="wrap">
              {search === undefined && <TextInput size="xs" w={260} placeholder={t("rules.search")} aria-label={t("rules.search")} value={typed} onChange={(event) => { setTyped(event.currentTarget.value); }} />}
              {place.kind !== "project" && (
                <Checkbox size="xs" label={t("rules.onlyDiffering", { number: all.filter((setting) => setting.differs).length })} checked={onlyDiffering} onChange={(event) => { setOnlyDiffering(event.currentTarget.checked); }} />
              )}
            </Group>
          )}
          <RuleGroups projectId={projectId} records={records} place={place} settings={all} search={search ?? found} onlyDiffering={onlyDiffering} />
        </Stack>
      )}
    </QueryState>
  );
};
